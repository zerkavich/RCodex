use super::*;
use workspace::review::compare::{self, Branch, Comparison};

#[derive(Default)]
pub(in crate::desktop) struct Branches {
    pub items: Vec<Branch>,
    pub listing: bool,
    pub message: Option<String>,
    pub base: String,
    pub label: String,
    pub busy: bool,
    pub error: Option<String>,
    pub patch: Arc<Patch>,
    pub details: String,
    list_epoch: u64,
    read_epoch: u64,
}
impl Desktop {
    pub(in crate::desktop) fn choose_base(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel != Some(Panel::Review) || self.review.dir != self.cwd() {
            return;
        }
        self.show_modal(Modal::BaseBranch, w, cx);
        let account = self.session.account_epoch;
        let dir = self.cwd();
        let state = &mut self.review.branches;
        state.list_epoch = state.list_epoch.wrapping_add(1);
        state.items.clear();
        state.listing = true;
        state.message = None;
        let epoch = state.list_epoch;
        let load = cx.background_executor().spawn(async move {
            let rows = compare::refs(&dir);
            (dir, rows)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (dir, result) = load.await;
            let _ = weak.update(ctx, |t, cx| {
                let state = &mut t.review.branches;
                if t.session.account_epoch != account
                    || t.review.dir != dir
                    || state.list_epoch != epoch
                {
                    return;
                }
                state.listing = false;
                match result {
                    Ok(items) => state.items = items,
                    Err(e) => state.message = Some(e.to_string()),
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(in crate::desktop) fn select_base(&mut self, full: String, w: &mut Win, cx: &mut Cx) {
        if self.review.dir != self.cwd() || self.panel != Some(Panel::Review) {
            return;
        }
        if self.review.branches.base != full
            && !self.review.branches.items.iter().any(|v| v.full == full)
        {
            return;
        }
        self.review.select(Scope::Branch);
        let dir = self.cwd();
        let account = self.session.account_epoch;
        let state = &mut self.review.branches;
        state.base = full.clone();
        state.busy = true;
        state.error = None;
        state.patch = Default::default();
        state.read_epoch = state.read_epoch.wrapping_add(1);
        let epoch = state.read_epoch;
        let load = cx.background_executor().spawn(async move {
            let result = compare::read(&dir, &full);
            (dir, result)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (dir, result) = load.await;
            let _ = weak.update(ctx, |t, cx| {
                let state = &mut t.review.branches;
                if t.session.account_epoch != account
                    || t.review.dir != dir
                    || state.read_epoch != epoch
                {
                    return;
                }
                state.busy = false;
                match result {
                    Ok(Comparison {
                        base,
                        head,
                        commits,
                        patch,
                    }) => {
                        state.label = format!("{} → HEAD", base.name);
                        state.details = format!(
                            "{commits} commit{} since the common ancestor with {} · HEAD {}",
                            if commits == 1 { "" } else { "s" },
                            base.name,
                            &head[..8]
                        );
                        state.patch = patch
                    }
                    Err(e) => state.error = Some(e.to_string()),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
}
