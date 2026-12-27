//! The dialog captures an immutable reference to the proposed plan so a
//! late stream update cannot silently change what the user approves.
use super::*;
use crate::model::Role;

#[derive(Default)]
pub(super) struct Proposal {
    thread: String,
    id: String,
    original: String,
    fresh: bool,
    invalid: bool,
}
impl Desktop {
    pub(super) fn show_plan(&mut self, id: String, w: &mut Win, cx: &mut Cx) {
        let Some(m) = self
            .chat()
            .messages
            .iter()
            .find(|m| m.id == id && m.role == Role::Plan)
        else {
            return;
        };
        let text = m.text.clone();
        self.proposal = Proposal {
            thread: self.session.active.clone(),
            id,
            original: text.clone(),
            ..Default::default()
        };
        self.show_modal(Modal::Implement, w, cx);
        self.queue_field.update(cx, |q, c| {
            q.set_value(text, w, c);
            q.set_selected_range(0..0, c);
            q.focus(w, c)
        })
    }
    pub(super) fn implement(&mut self, w: &mut Win, cx: &mut Cx) {
        let plan = &self.proposal;
        let text = self.queue_field.read(cx).value().to_string();
        if self.modal != Some(Modal::Implement)
            || plan.thread != self.session.active
            || text.trim().is_empty()
        {
            return;
        }
        let fresh = plan.fresh;
        if fresh {
            self.prev_scroll()
        }
        let plan = &self.proposal;
        if !self
            .session
            .implement_plan(&plan.id, &plan.original, &text, fresh)
        {
            self.proposal.invalid = true;
            cx.notify();
            return;
        }
        if fresh {
            self.changed_thread(w, cx)
        } else {
            self.dismiss(w, cx)
        }
        self.chat_scroll.scroll_to_bottom();
        cx.notify()
    }
    pub(super) fn plan_view(&self, c: Colors, cx: &mut Cx) -> Div {
        let p = &self.proposal;
        let mut options = row().w_full().gap(px(6.));
        for (i, title) in ["This chat", "New chat"].into_iter().enumerate() {
            let chosen = (i == 1) == p.fresh;
            options = options.child(
                tile(("plan-mode", i), cx, move |t, _, _| {
                    t.proposal.fresh = i == 1
                })
                .gap(px(6.))
                .h(px(30.))
                .rounded_full()
                .px(px(11.))
                .text_size(px(13.))
                .bg(rgb(if chosen { c.badge } else { c.pop }))
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon(
                    if chosen { "circle-check" } else { "circle" },
                    14.,
                    if chosen { c.fg } else { c.muted },
                ))
                .child(title),
            )
        }
        let access = if p.fresh && self.chat().access == Access::Full {
            Access::Workspace
        } else {
            self.chat().access.clone()
        };
        let empty = self.queue_field.read(cx).value().trim().is_empty();
        col().w_full().gap(px(12.))
            .child(options)
            .child(div().p(px(9.)).rounded(px(12.)).bg(rgb(c.bg))
                .child(Textarea::new(&self.queue_field).appearance(false).bordered(false).aria_label(tr("Edit proposed plan"))
                    .text_size(px(14.)).line_height(px(21.))))
            .child(row().gap(px(7.)).text_size(px(12.5)).text_color(rgb(c.muted))
                .child(icon("folder",14.,c.muted)).child(label(self.cwd()).flex_1()).child(label(access.title())))
            .when(p.invalid,|s|s.child(div().text_color(rgb(c.bad)).child(tr("The plan or chat is no longer available. Close this dialog and check the latest reply."))))
            .child(row().justify_end().gap(px(9.))
                .child(pill("plan-back",tr("Cancel"),false,c,cx,|t,w,cx|t.dismiss(w,cx)))
                .child(pill("implement",tr("Yes, implement this plan"),true,c,cx,|t,w,cx|t.implement(w,cx)).opacity(if empty{0.4}else{1.})))
    }
}
