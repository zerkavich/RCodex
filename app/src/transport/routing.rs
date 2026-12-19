//! All windows in one app instance use the same local app-server connection.
//! Ordinary notifications are broadcast. A reply has one original caller,
//! and only one window can return a decision to a server-initiated request.
use super::*;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, MutexGuard},
};
type Window = u64;
#[derive(Default)]
struct Routes {
    settings: u64,
    windows: BTreeMap<Window, Sender<Value>>,
    next_window: Window,
    next_call: u64,
    replies: HashMap<u64, Window>,
    controllers: HashMap<String, Window>,
    busy: HashMap<String, Window>,
    review_calls: HashMap<u64, String>,
    reviews: HashMap<String, String>,
    turns: HashMap<String, (String, std::time::Instant)>,
    pending: HashMap<String, (Window, String, Value)>,
    drafts: HashMap<String, Window>,
    offline: bool,
    proxy_connected: bool,
}
#[derive(Clone, Default)]
pub(super) struct Hub(Arc<Mutex<Routes>>);

impl Hub {
    fn lock(&self) -> MutexGuard<'_, Routes> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn join(&self) -> (Window, Receiver<Value>) {
        let (send, rx) = async_channel::bounded(2048);
        let mut r = self.lock();
        r.next_window += 1;
        let id = r.next_window;
        if r.offline {
            let _=send.try_send(json!({"method":"local/disconnected","params":{"message":"The connection has closed."}}));
        } else if r.proxy_connected {
            let _ =
                send.try_send(json!({"method":"local/proxyConnected","params":{"connected":true}}));
        }
        r.windows.insert(id, send);
        (id, rx)
    }
    pub(super) fn request(&self, owner: Window, method: &str, params: &Value) -> u64 {
        let mut r = self.lock();
        r.next_call += 1;
        let id = r.next_call;
        r.replies.insert(id, owner);
        if matches!(
            method,
            "thread/resume"
                | "turn/start"
                | "thread/queue/start"
                | "thread/prepareApprovedPlan"
                | "review/start"
                | "thread/compact/start"
        ) && let Some(key) = params["threadId"].as_str()
            && !key.is_empty()
        {
            if method == "review/start" {
                r.review_calls.insert(id, key.into());
            }
            r.controllers.insert(key.into(), owner);
            r.busy.insert(key.into(), owner);
        }
        id
    }
    pub(super) fn can_answer(&self, owner: Window, id: &Value) -> bool {
        let mut r = self.lock();
        let key = id.to_string();
        if r.pending.get(&key).is_some_and(|(win, _, _)| *win != owner) {
            return false;
        }
        r.pending.remove(&key).is_some()
    }
    pub(super) fn version(&self, bump: bool) -> u64 {
        let mut r = self.lock();
        if bump {
            r.settings = r.settings.wrapping_add(1)
        }
        r.settings
    }
    pub(super) fn running(&self, key: &str) -> Option<(String, std::time::Instant)> {
        self.lock().turns.get(key).cloned()
    }
    pub(super) fn multiple(&self) -> bool {
        self.lock().windows.len() > 1
    }
    pub(super) fn can_write(&self, owner: Window, key: &str) -> bool {
        self.lock().busy.get(key).is_none_or(|v| *v == owner)
    }
    pub(super) fn controls(&self, owner: Window, key: &str) -> bool {
        self.lock().controllers.get(key).is_none_or(|v| *v == owner)
    }
    pub(super) fn claim(&self, owner: Window, id: &str, write: bool) -> bool {
        let mut r = self.lock();
        if let Some(win) = r.drafts.get(id) {
            return *win == owner;
        }
        if write {
            r.drafts.insert(id.to_owned(), owner);
        }
        true
    }
    pub(super) fn idle(&self, owner: Window, keep: impl Fn(&str) -> bool) {
        self.lock().busy.retain(|key, w| *w != owner || keep(key))
    }
    pub(super) fn leave(&self, window: Window) -> Vec<Value> {
        let mut r = self.lock();
        r.windows.remove(&window);
        r.replies.retain(|_, w| *w != window);
        r.controllers.retain(|_, w| *w != window);
        let Routes {
            replies,
            review_calls,
            ..
        } = &mut *r;
        review_calls.retain(|id, _| replies.contains_key(id));
        r.busy.retain(|_, w| *w != window);
        r.drafts.retain(|_, w| *w != window);
        let mut canceled = vec![];
        r.pending.retain(|_,(w,_,id)|{
            if *w!=window{return true}
            canceled.push(json!({"id":id,"error":{"code":-32000,"message":"The window receiving this request was closed."}}));false
        });
        canceled
    }
    fn select(&self, msg: &Value) -> Vec<Sender<Value>> {
        let mut r = self.lock();
        let Some(method) = msg["method"].as_str() else {
            let Some(id) = msg["id"].as_u64() else {
                return vec![];
            };
            let Some(win) = r.replies.remove(&id) else {
                return vec![];
            };
            if let Some(key) = r.review_calls.remove(&id)
                && let Some(parent) = msg["result"]["turn"]["id"]
                    .as_str()
                    .filter(|v| !v.is_empty())
            {
                r.reviews.insert(key.clone(), parent.into());
                r.turns
                    .insert(key, (parent.into(), std::time::Instant::now()));
            }
            return r.windows.get(&win).cloned().into_iter().collect();
        };
        let params = &msg["params"];
        let key = params["threadId"]
            .as_str()
            .or_else(|| params["conversationId"].as_str())
            .unwrap_or_default();
        if !msg["id"].is_null() {
            let Some(win) = r
                .controllers
                .get(key)
                .or_else(|| r.windows.keys().next())
                .copied()
            else {
                return vec![];
            };
            let id = msg["id"].to_string();
            if r.pending.contains_key(&id) {
                return vec![];
            }
            r.pending
                .insert(id, (win, key.to_owned(), msg["id"].clone()));
            return r.windows.get(&win).cloned().into_iter().collect();
        }
        match method {
            "turn/started" => {
                if let Some(id) = params["turn"]["id"].as_str()
                    && !id.is_empty()
                    && !key.is_empty()
                {
                    if r.reviews.get(key).is_some_and(|parent| parent != id) {
                        return vec![];
                    }
                    r.turns
                        .insert(key.to_owned(), (id.into(), std::time::Instant::now()));
                    if let Some(owner) = r.controllers.get(key).copied() {
                        r.busy.insert(key.to_owned(), owner);
                    }
                }
            }
            "serverRequest/resolved" => {
                r.pending.remove(&params["requestId"].to_string());
            }
            "turn/completed" | "thread/closed" | "thread/deleted" => {
                // A late completion must not orphan an approval in the current turn.
                if method == "turn/completed"
                    && let Some((active, _)) = r.turns.get(key)
                    && params["turn"]["id"].as_str() != Some(active.as_str())
                {
                    return vec![];
                }
                r.reviews.remove(key);
                r.turns.remove(key);
                r.pending.retain(|_, (_, topic, _)| topic != key);
                if method != "turn/completed" {
                    r.controllers.remove(key);
                    r.busy.remove(key);
                }
            }
            "local/disconnected" => {
                r.offline = true;
                r.proxy_connected = false;
                r.review_calls.clear();
                r.reviews.clear();
                r.turns.clear();
                r.pending.clear();
                r.busy.clear();
                r.replies.clear()
            }
            "local/proxyConnected" => r.proxy_connected = params["connected"] == true,
            _ => {}
        }
        r.windows.values().cloned().collect()
    }
    pub(super) fn deliver(&self, msg: Value) {
        // Never hold the routing lock while waiting for a UI queue to drain.
        let mut targets = self.select(&msg);
        let Some(last) = targets.pop() else { return };
        for send in targets {
            let _ = send.send_blocking(msg.clone());
        }
        let _ = last.send_blocking(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_share_notifications_but_not_call_results_or_decisions() {
        let hub = Hub::default();
        let (a, rx) = hub.join();
        let (b, ry) = hub.join();
        let read = hub.request(a, "account/read", &Value::Null);
        let turn = hub.request(b, "turn/start", &json!({"threadId":"shared"}));
        assert!(!hub.can_write(a, "shared") && hub.can_write(b, "shared"));
        assert_ne!(turn, read);
        hub.deliver(json!({"id":turn,"result":{"turn":{"id":"t"}}}));
        hub.deliver(json!({"id":read,"result":{"test":true}}));
        assert_eq!(rx.try_recv().unwrap()["id"], read);
        assert_eq!(ry.try_recv().unwrap()["id"], turn);
        hub.deliver(json!({"method":"turn/started","params":{"threadId":"shared"}}));
        assert_eq!(rx.try_recv().unwrap(), ry.try_recv().unwrap());
        let question = json!({"id":"confirm","method":"item/permissions/requestApproval","params":{"threadId":"shared"}});
        hub.deliver(question.clone());
        hub.deliver(question.clone());
        assert!(rx.is_empty() && !hub.can_answer(a, &question["id"]));
        assert_eq!(ry.try_recv().unwrap(), question);
        assert!(ry.is_empty());
        assert!(hub.can_answer(b, &question["id"]));
        hub.idle(b, |_| false);
        assert!(hub.can_write(a, "shared"));
        assert!(hub.claim(a, "draft-id", true) && !hub.claim(b, "draft-id", false));
        hub.deliver(question);
        let cancelled = hub.leave(b);
        assert_eq!(cancelled.len(), 1);
        assert!(cancelled[0]["result"].is_null() && cancelled[0]["error"].is_object());
        assert!(!hub.multiple() && hub.controls(a, "shared"));
        hub.deliver(json!({"method":"thread/status/changed","params":{"threadId":"shared"}}));
        assert_eq!(rx.len(), 1)
    }
    #[test]
    fn stale_turn_completion_preserves_other_turns_decision() {
        let hub = Hub::default();
        let (a, _rx) = hub.join();
        let (b, _ry) = hub.join();
        let req = hub.request(b, "review/start", &json!({"threadId":"topic"}));
        hub.deliver(json!({"id":req,"result":{"turn":{"id":"review"}}}));
        hub.deliver(
            json!({"method":"turn/started","params":{"threadId":"topic","turn":{"id":"worker"}}}),
        );
        hub.deliver(json!({"id":222,"method":"item/permissions/requestApproval","params":{"threadId":"topic"}}));
        for stale in ["worker", "previous"] {
            hub.deliver(json!({"method":"turn/completed","params":{"threadId":"topic","turn":{"id":stale}}}));
            assert_eq!(hub.running("topic").unwrap().0, "review");
            assert!(!hub.can_answer(a, &json!(222)));
        }
        assert!(hub.can_answer(b, &json!(222)));
        hub.deliver(
            json!({"method":"turn/completed","params":{"threadId":"topic","turn":{"id":"review"}}}),
        );
        assert!(hub.running("topic").is_none());
        hub.deliver(
            json!({"method":"turn/started","params":{"threadId":"topic","turn":{"id":"new"}}}),
        );
        assert_eq!(hub.running("topic").unwrap().0, "new");
    }
    #[test]
    fn closing_a_subscriber_does_not_release_another_windows_request() {
        let hub = Hub::default();
        let (a, rx) = hub.join();
        let (b, ry) = hub.join();
        let id = hub.request(a, "thread/list", &json!({}));
        hub.request(a, "thread/resume", &json!({"threadId":"x"}));
        assert!(hub.claim(b, "saved", true));
        assert!(hub.leave(b).is_empty());
        assert!(hub.claim(a, "saved", true) && ry.is_closed());
        hub.deliver(json!({"id":id,"result":{}}));
        assert_eq!(rx.len(), 1);
        hub.deliver(
            json!({"id":1,"method":"item/tool/requestUserInput","params":{"threadId":"x"}}),
        );
        hub.deliver(
            json!({"method":"serverRequest/resolved","params":{"threadId":"x","requestId":1}}),
        );
        assert!(hub.leave(a).is_empty())
    }
}
