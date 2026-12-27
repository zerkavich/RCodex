use super::*;
use std::ops::RangeInclusive;

// The draft carries the visible text, including its side of the comparison.
// We deliberately do not resolve a deleted line against today's working tree.
#[derive(Clone, Debug)]
pub(super) struct Note {
    folder: String,
    slot: String,
    scope: Scope,
    base: String,
    path: String,
    file: usize,
    key: u64,
    source: usize,
    before: bool,
    span: RangeInclusive<u32>,
    excerpt: Vec<(u32, String)>,
}
fn number(line: &workspace::review::Line, before: bool) -> Option<u32> {
    if before { line.left } else { line.right }
}
impl Note {
    fn from_line(file: &File, source: usize, before: bool) -> Option<Self> {
        let line = file.lines.get(source)?;
        let n = number(line, before)?;
        Some(Self {
            folder: String::new(),
            slot: String::new(),
            scope: Scope::All,
            base: String::new(),
            path: file.path.clone(),
            file: 0,
            key: stamp(file),
            source,
            before,
            span: n..=n,
            excerpt: vec![(n, truncate(&line.text, 500))],
        })
    }
    fn grow(&mut self, file: &File, up: bool) -> bool {
        let Some(line) = file.lines.get(self.source) else {
            return false;
        };
        if self.excerpt.len() >= 12 || number(line, self.before).is_none() {
            return false;
        }
        let Some(target) = (if up {
            self.span.start().checked_sub(1)
        } else {
            self.span.end().checked_add(1)
        }) else {
            return false;
        };
        let candidates = &file.lines;
        let next = |l: &&workspace::review::Line| l.kind != Kind::Hunk && l.kind != Kind::Notice;
        let hit = |l: &&workspace::review::Line| number(l, self.before) == Some(target);
        let result = if up {
            candidates[..self.source]
                .iter()
                .rev()
                .take_while(next)
                .find(hit)
        } else {
            candidates[self.source + 1..]
                .iter()
                .take_while(next)
                .find(hit)
        };
        let Some(value) = result else { return false };
        let row = (target, truncate(&value.text, 500));
        if up {
            self.excerpt.insert(0, row);
            self.span = target..=*self.span.end()
        } else {
            self.excerpt.push(row);
            self.span = *self.span.start()..=target
        }
        true
    }
    fn title(&self) -> String {
        let mut line = self.span.start().to_string();
        if self.span.start() != self.span.end() {
            line.push_str(&format!("-{}", self.span.end()))
        }
        let which = if self.before { "before" } else { "after" };
        let base = if self.base.is_empty() {
            self.scope.label()
        } else {
            &self.base
        };
        format!("{}:{line} ({which}, {base})", self.path)
    }
    fn draft(&self, feedback: &str) -> String {
        let mut out = format!("Review comment on {}\n\n", self.title());
        for (_, line) in &self.excerpt {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n')
        }
        if !feedback.trim().is_empty() {
            out.push('\n');
            out.push_str(feedback.trim())
        }
        out
    }
    fn same(&self, desktop: &Desktop) -> bool {
        let state = &desktop.review;
        self.slot == desktop.chat().draft_id
            && self.folder == desktop.cwd()
            && self.scope == state.scope
            && (self.scope != Scope::Branch || self.base == state.branches.label)
            && state
                .patch()
                .files
                .get(self.file)
                .is_some_and(|f| f.path == self.path && stamp(f) == self.key)
    }
}
impl Desktop {
    pub(in crate::desktop) fn start_comment(
        &mut self,
        file: usize,
        source: usize,
        before: bool,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let patch = self.review.patch();
        let Some(f) = patch.files.get(file) else {
            return;
        };
        let Some(mut note) = Note::from_line(f, source, before) else {
            return;
        };
        note.file = file;
        note.slot = self.chat().draft_id.clone();
        note.folder = self.cwd();
        note.scope = self.review.scope;
        if note.scope == Scope::Branch {
            note.base = self.review.branches.label.clone()
        }
        self.review.note = Some(note);
        self.show_modal(Modal::DiffComment, w, cx);
        self.queue_field.update(cx, |s, c| {
            s.set_value("", w, c);
            s.focus(w, c)
        })
    }
    fn adjust_note(&mut self, direction: Option<bool>, cx: &mut Cx) {
        let patch = self.review.patch();
        if let Some(n) = &mut self.review.note
            && let Some(file) = patch.files.get(n.file)
            && n.key == stamp(file)
        {
            if let Some(up) = direction {
                n.grow(file, up);
            } else if let Some(part) = Note::from_line(file, n.source, n.before) {
                n.span = part.span;
                n.excerpt = part.excerpt
            }
            cx.notify()
        }
    }
    pub(in crate::desktop) fn add_review_note(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(note) = self.review.note.as_ref().filter(|note| note.same(self)) else {
            return;
        };
        let value = note.draft(&self.queue_field.read(cx).value());
        self.dismiss(w, cx);
        if self.last_bounds.0 < 700. {
            self.close_panel(w, cx)
        } else {
            self.web_zoom = false
        }
        let main = self.session.chat_mut();
        if !main.draft.text.is_empty() {
            main.draft.text.push_str("\n\n")
        }
        main.draft.text.push_str(&value);
        main.draft_version += 1;
        self.sync_editor(w, cx);
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(in crate::desktop) fn comment_view(&self, height: f32, c: Colors, cx: &mut Cx) -> Div {
        let Some(n) = &self.review.note else {
            return div();
        };
        let active = n.same(self);
        let text = n.title();
        let mut rows = col()
            .w_full()
            .font_family(self.prefs().fonts.mono())
            .text_size(px(13.))
            .line_height(px(20.));
        for (ln, source) in &n.excerpt {
            rows = rows.child(
                row()
                    .gap(px(12.))
                    .w_full()
                    .child(
                        label(ln.to_string())
                            .w(px(38.))
                            .text_right()
                            .text_color(rgb(c.muted)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(source.clone())
                            .text_color(rgb(match source.as_bytes().first() {
                                Some(b'+') => c.good,
                                Some(b'-') => c.bad,
                                _ => c.fg,
                            })),
                    ),
            )
        }
        div().w_full().child(col().id("comment-scroll").w_full().max_h(px((height-145.).max(130.))).overflow_y_scroll().child(
          col().w_full().flex_shrink_0().gap(px(10.))
            .child(row().w_full().gap(px(6.)).text_color(rgb(c.subtle)).text_size(px(13.))
                .child(icon("file-code",15.,c.muted)).child(label(text).flex_1())
                .when(n.excerpt.len()>1,|s|s.child(button("reset-note","rotate-ccw","Reset line range",c,cx,|t,_,cx|t.adjust_note(None,cx))))
                .child(button("note-up","arrow-up","Include line above",c,cx,|t,_,cx|t.adjust_note(Some(true),cx)))
                .child(button("note-down","arrow-down","Include line below",c,cx,|t,_,cx|t.adjust_note(Some(false),cx))))
            .child(div().id("comment-snippet").p(px(10.)).bg(rgb(c.bg)).rounded(px(10.)).max_h(px(140.)).overflow_y_scroll().child(rows))
            .child(div().p(px(10.)).bg(rgb(c.bg)).border_1().border_color(rgb(c.border)).rounded(px(10.))
                .child(Textarea::new(&self.queue_field).appearance(false).bordered(false).aria_label(tr("Review comment")).text_size(px(14.)).line_height(px(21.))))
            .when(!active,|d|d.child(div().text_color(rgb(c.bad)).text_size(px(13.)).child(tr("The chat or diff changed. Copy this comment and select the lines again."))))
            .child(row().w_full().gap(px(8.))
                .child(button("copy-comment","copy","Copy comment",c,cx,|t,_,cx|if let Some(n)=&t.review.note{clipboard(n.draft(&t.queue_field.read(cx).value()),cx)}))
                .child(space())
                .child(pill("discard-comment",tr("Cancel"),false,c,cx,|t,w,cx|t.dismiss(w,cx)))
                .child(pill("add-comment",tr("Add to chat"),true,c,cx,Self::add_review_note).opacity(if active{1.}else{0.4})
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(
                            tr("Add to chat  Ctrl+Enter"),
                            None,
                            c,
                            c.bg == 0xffffff,
                            w,
                            cx,
                        )
                    }))))
          )
    }
}

#[cfg(test)]
mod tests {
    use super::{Note, Patch};
    #[test]
    fn review_range_respects_deletions_replacements_and_hunk_boundaries() {
        let p=Patch::parse("diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -13,3 +18,4 @@\n val\n-old\n+first\n+second\n tail\n@@ -16 +22 @@\n-later\n+next\n".into());
        let f = &p.files[0];
        let mut note = Note::from_line(f, 4, false).unwrap();
        assert!(note.grow(f, true) && note.grow(f, true) && note.grow(f, false));
        assert!(!note.grow(f, false) && !note.grow(f, true));
        assert_eq!(
            note.draft("  why?  "),
            "Review comment on x.rs:18-21 (after, All changes)\n\n     val\n    +first\n    +second\n     tail\n\nwhy?"
        );
        let mut old = Note::from_line(f, 2, true).unwrap();
        assert!(old.grow(f, true) && old.grow(f, false));
        let text = old.draft("");
        assert!(
            text.contains("x.rs:13-15 (before,")
                && text.contains("-old")
                && !text.contains("+first")
        );
        assert!(Note::from_line(f, 2, false).is_none() && Note::from_line(f, 0, true).is_none());
    }
}
