//! Page selection is a short-lived DOM interaction specific to the browser tab.
//! There is no general JavaScript bridge to native commands. The result goes
//! to a preview in the client. No text is sent automatically to an agent.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Element,
    Screenshot,
    Annotate,
}
#[derive(Clone, Debug)]
pub struct Pending {
    pub id: u64,
    pub token: String,
    pub url: String,
    pub thread: String,
    pub intent: Intent,
}
impl Browser {
    pub fn selecting(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.intent == Intent::Element)
    }
    pub fn begin(&mut self, thread: String, intent: Intent) -> Option<String> {
        self.cancel();
        let tab = self.current()?;
        if !tab.visible || tab.loading || !allowed(&tab.url) {
            return None;
        }
        let token = uuid::Uuid::new_v4().simple().to_string();
        let page = tab.view.as_ref()?;
        let pending = Pending {
            id: tab.id,
            token: token.clone(),
            url: tab.url.clone(),
            thread,
            intent,
        };
        page.command(match intent {
            Intent::Element => Op::Select(token.clone()),
            Intent::Screenshot | Intent::Annotate => Op::Capture(token.clone()),
        });
        self.pending = Some(pending);
        Some(token)
    }
    pub fn cancel(&mut self) {
        if let Some(p) = self.pending.take()
            && p.intent == Intent::Element
            && let Some(tab) = self.tabs.iter().find(|v| v.id == p.id)
            && let Some(view) = &tab.view
        {
            view.command(Op::Deselect(p.token))
        }
    }
    pub fn accept(
        &mut self,
        id: u64,
        token: &str,
        thread: &str,
        intent: Intent,
    ) -> Option<Pending> {
        let p = self.pending.as_ref()?;
        if p.token != token || p.id != id || p.intent != intent {
            return None;
        }
        let pending = p.clone();
        self.cancel();
        let tab = self.current()?;
        (pending.thread == thread && tab.id == id && tab.visible && tab.url == pending.url)
            .then_some(pending)
    }
    pub fn poll_selection(&mut self, token: &str) -> bool {
        if self
            .pending
            .as_ref()
            .is_none_or(|p| p.token != token || p.intent != Intent::Element)
        {
            return false;
        }
        if let Some(p) = self.view() {
            p.command(Op::SelectionResult(token.into()));
            true
        } else {
            self.cancel();
            false
        }
    }
}

// WebView2 exposes rendered elements through the document API. Attach the
// listeners only after a user gesture, ignore input controls, and dispose of
// them on Escape, click, navigation or cancellation. Text is bounded twice.
pub(super) fn selector(token: &str) -> String {
    debug_assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    r##"(()=>{
        const key="__rustPick_@token";
        const state={result:null};
        const outline=document.createElement("div");
        outline.style.cssText="position:fixed;z-index:2147483647;pointer-events:none;border:2px solid #479dff;background:rgba(58,144,255,.12);border-radius:5px;display:none;box-sizing:border-box";
        const tag=document.createElement("div");
        tag.style.cssText="position:absolute;top:2px;left:2px;padding:3px 6px;background:#176bd2;color:white;font:12px 'Segoe UI',sans-serif;border-radius:4px;white-space:nowrap;pointer-events:none";
        outline.append(tag);
        document.documentElement.append(outline);
        const skip="input,textarea,select,option,[contenteditable]:not([contenteditable=false]),iframe,object,embed,canvas,script,style,[role=textbox],[role=combobox],[aria-hidden=true]";
        const allowed=el=>el && el instanceof Element && el!==outline && el!==document.documentElement && el!==document.body && !el.closest(skip);
        function clear(){
            outline.remove();
            window.removeEventListener("pointermove",move,true);
            window.removeEventListener("click",pick,true);
            window.removeEventListener("keydown",keyDown,true);
            window.removeEventListener("pagehide",cancel,true);
            clearTimeout(expire);
        }
        function cancel(){clear();state.result={cancelled:true}}
        function move(e){
            const el=e.target;
            if(!allowed(el)){outline.style.display="none";return}
            const r=el.getBoundingClientRect();
            Object.assign(outline.style,{display:"block",left:r.left+"px",top:r.top+"px",width:r.width+"px",height:r.height+"px"});
            tag.textContent="<"+el.tagName.toLowerCase()+">  ·  Click to select  ·  Esc";
        }
        function keyDown(e){
            if(e.key==="Escape"){e.preventDefault();e.stopImmediatePropagation();cancel()}
        }
        function pick(e){
            if(!e.isTrusted)return;
            e.preventDefault();e.stopImmediatePropagation();
            const el=e.target;
            if(!allowed(el)){cancel();return}
            clear();
            const r=el.getBoundingClientRect();
            const text=el.querySelector(skip)?"":(el.innerText||"");
            state.result={tag:el.tagName.toLowerCase().slice(0,32),text:text.slice(0,1400),width:Math.round(r.width),height:Math.round(r.height)};
        }
        const expire=setTimeout(cancel,120000);
        state.cancel=cancel;
        Object.defineProperty(window,key,{value:state,configurable:true});
        window.addEventListener("pointermove",move,true);
        window.addEventListener("click",pick,true);
        window.addEventListener("keydown",keyDown,true);
        window.addEventListener("pagehide",cancel,true);
        return true;
    })()"##.replace("@token",token)
}
// The debug window renders its own loopback fixture. Exercise the same
// hit-testing and serialization as a user selection without moving the mouse.
#[cfg(debug_assertions)]
pub(super) fn exercise_local_fixture(script: &str) -> String {
    script.replace("return true;",r#"const target=document.getElementById("qa-pick");
        if(target){move({target});pick({target,isTrusted:true,preventDefault(){},stopImmediatePropagation(){}})}
        return true;"#)
}
pub(super) fn selection_status(token: &str) -> String {
    format!(
        r#"(()=>{{let v=window["__rustPick_{token}"];return v?v.result:{{cancelled:true}}}})()"#
    )
}
pub(super) fn cancel_selection(token: &str) -> String {
    format!(
        r#"(()=>{{const key="__rustPick_{token}";window[key]?.cancel();delete window[key]}})()"#
    )
}
pub fn excerpt(raw: &str, url: &str) -> Option<String> {
    if raw.len() > 12_000 || !allowed(url) {
        return None;
    }
    let response: serde_json::Value = serde_json::from_str(raw).ok()?;
    if response["cancelled"] == true {
        return None;
    }
    let tag = response["tag"].as_str()?;
    if tag.is_empty()
        || tag.len() > 32
        || !tag
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return None;
    }
    if matches!(
        tag,
        "input" | "textarea" | "select" | "option" | "iframe" | "script" | "style"
    ) {
        return None;
    }
    let width = response["width"].as_u64()?.min(65535);
    let height = response["height"].as_u64()?.min(65535);
    let text = crate::model::one_line(response["text"].as_str()?, 1400);
    let summary = if text.is_empty() {
        String::new()
    } else {
        format!("\n> {text}")
    };
    let mut url = Url::parse(url).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    Some(format!(
        "Selected <{tag}> ({width} × {height}) on {url}{summary}"
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_excerpt_rejects_form_controls_and_drops_link_parameters() {
        let raw = r#"{"tag":"h1","text":"First\npage","width":120,"height":24}"#;
        assert_eq!(
            excerpt(raw, "https://site.example/a?a=b#here").unwrap(),
            "Selected <h1> (120 × 24) on https://site.example/a\n> First page"
        );
        assert!(excerpt(&raw.replace("h1", "input"), "https://site.example").is_none());
        assert!(excerpt("null", "https://site.example").is_none());
        assert!(excerpt(raw, "file:///example").is_none());
    }
}
