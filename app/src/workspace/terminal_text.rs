//! Positions are display cells relative to the live screen. Scrollback rows
//! have negative numbers. Search never writes to the PTY or executes text.
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use vt100::Screen;
type Pos = (i32, u16);
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Span {
    start: Pos,
    end: Pos,
}
impl Span {
    fn contains(self, p: Pos) -> bool {
        self.start <= p && p < self.end
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Highlight,
    Current,
    Selection,
}
#[derive(Debug, Default)]
pub struct Grid {
    anchor: Option<Pos>,
    head: Option<Pos>,
    dragging: bool,
    hits: Vec<Span>,
    active: usize,
    limit: bool,
    dirty: bool,
}
const MAX_MATCHES: usize = 10_000;
fn column(s: &Screen, r: u16, c: u16) -> u16 {
    if s.cell(r, c).is_some_and(vt100::Cell::is_wide_continuation) {
        c.saturating_sub(1)
    } else {
        c
    }
}
fn point(s: &Screen, r: u16, c: u16) -> Pos {
    let (rows, cols) = s.size();
    let r = r.min(rows.saturating_sub(1));
    (
        i32::from(r) - s.scrollback() as i32,
        column(s, r, c.min(cols)),
    )
}
fn category(ch: char) -> u8 {
    if ch.is_whitespace() {
        0
    } else if ch.is_alphanumeric() || "_-/\\:.$~".contains(ch) {
        1
    } else {
        2
    }
}
impl Grid {
    pub fn reset(&mut self) {
        self.clear_selection();
        self.dirty = true;
        self.hits.clear();
        self.active = 0;
        self.limit = false
    }
    pub fn clear_selection(&mut self) {
        self.anchor = None;
        self.head = None;
        self.dragging = false
    }
    pub fn press(&mut self, s: &Screen, r: u16, c: u16, count: usize, extend: bool) {
        let (_, cols) = s.size();
        let p = point(s, r, c);
        self.dragging = count == 1;
        if count >= 3 {
            self.anchor = Some((p.0, 0));
            self.head = Some((p.0, cols))
        } else if count == 2 {
            let kind = |col: u16| {
                s.cell(r, column(s, r, col))
                    .and_then(|cell| cell.contents().chars().next())
                    .map_or(0, category)
            };
            let mut a = p.1.min(cols.saturating_sub(1));
            let mut b = a + 1;
            let clicked = kind(a);
            while a > 0 && kind(a - 1) == clicked {
                a -= 1
            }
            while b < cols && kind(b) == clicked {
                b += 1
            }
            self.anchor = Some((p.0, a));
            self.head = Some((p.0, b));
        } else {
            if self.anchor.is_none() || !extend {
                self.anchor = Some(p)
            }
            self.head = Some(p)
        }
    }
    pub fn dragging(&self) -> bool {
        self.dragging
    }
    pub fn drag(&mut self, s: &Screen, r: u16, c: u16, done: bool) {
        if self.dragging {
            self.head = Some(point(s, r, c));
            self.dragging = !done
        }
    }
    fn span(&self) -> Option<Span> {
        let (a, b) = (self.anchor?, self.head?);
        (a != b).then_some(Span {
            start: a.min(b),
            end: a.max(b),
        })
    }
    pub fn has_selection(&self) -> bool {
        self.span().is_some()
    }
    pub fn selection(&self, s: &mut Screen) -> Option<String> {
        let range = self.span()?;
        let (rows, cols) = s.size();
        let saved = s.scrollback() as i32;
        if range.start.0 >= -saved && range.end.0 < i32::from(rows) - saved {
            return Some(s.contents_between(
                (range.start.0 + saved) as u16,
                range.start.1,
                (range.end.0 + saved) as u16,
                range.end.1,
            ));
        }
        let mut out = String::new();
        let mut top = -saved;
        for row in range.start.0..=range.end.0 {
            if row < top || row >= top + i32::from(rows) {
                s.set_scrollback((-row).max(0) as usize);
                top = -(s.scrollback() as i32)
            }
            if row < top || row >= top + i32::from(rows) {
                s.set_scrollback(saved as usize);
                return None;
            }
            let left = if row == range.start.0 {
                range.start.1
            } else {
                0
            };
            let right = if row == range.end.0 {
                range.end.1
            } else {
                cols
            };
            let r = (row - top) as u16;
            out.push_str(&s.contents_between(r, left, r, right));
            if row != range.end.0 && !s.row_wrapped(r) {
                out.push('\n')
            }
        }
        s.set_scrollback(saved as usize);
        Some(out)
    }
    pub fn mark(&self, r: u16, c: u16, offset: usize, searching: bool) -> Option<Mark> {
        let p = (i32::from(r) - offset as i32, c);
        if self.span().is_some_and(|v| v.contains(p)) {
            return Some(Mark::Selection);
        }
        if !searching {
            return None;
        }
        let i = self.hits.partition_point(|v| v.end <= p);
        self.hits.get(i).filter(|v| v.contains(p)).map(|_| {
            if self.active == i {
                Mark::Current
            } else {
                Mark::Highlight
            }
        })
    }
    pub fn status(&self) -> String {
        if self.dirty {
            return String::new();
        }
        if self.hits.is_empty() {
            return "0/0".into();
        }
        format!(
            "{}/{}{}",
            self.active + 1,
            self.hits.len(),
            if self.limit { "+" } else { "" }
        )
    }
    fn reveal(&self, s: &mut Screen) {
        let Some(hit) = self.hits.get(self.active) else {
            return;
        };
        let visible = s.size().0 as i32;
        let row = hit.start.0 + s.scrollback() as i32;
        if row < 0 || row >= visible {
            s.set_scrollback((visible / 2 - hit.start.0).max(0) as usize)
        }
    }
    pub fn step(&mut self, s: &mut Screen, back: bool) {
        let total = self.hits.len();
        if total == 0 {
            return;
        }
        self.active = if back {
            (self.active + total - 1) % total
        } else {
            (self.active + 1) % total
        };
        self.reveal(s)
    }
    pub fn search(&mut self, s: &mut Screen, query: &str, case: bool) {
        self.hits.clear();
        self.active = 0;
        self.limit = false;
        self.dirty = false;
        if query.is_empty() || query.len() > 4096 {
            self.dirty = true;
            return;
        }
        let term = if case {
            query.to_owned()
        } else {
            query.to_lowercase()
        };
        let saved = s.scrollback();
        let (rows, cols) = s.size();
        s.set_scrollback(usize::MAX);
        let mut next = -(s.scrollback() as i32);
        let mut line = String::new();
        let mut locations = Vec::<(usize, Pos, Pos)>::new();
        'pages: loop {
            let offset = s.scrollback();
            for (row, contents) in s.rows(0, cols).enumerate() {
                let absolute = row as i32 - offset as i32;
                if absolute < next {
                    continue;
                }
                let mut col = 0u16;
                for grapheme in contents.graphemes(true) {
                    let width = grapheme.width().max(1) as u16;
                    locations.push((
                        line.len(),
                        (absolute, col),
                        (absolute, col.saturating_add(width)),
                    ));
                    if case {
                        line.push_str(grapheme)
                    } else if grapheme.is_ascii() {
                        line.push(grapheme.as_bytes()[0].to_ascii_lowercase() as char)
                    } else {
                        line.extend(grapheme.chars().flat_map(char::to_lowercase))
                    }
                    col = col.saturating_add(width)
                }
                if !s.row_wrapped(row as u16)
                    || absolute == i32::from(rows) - 1
                    || line.len() > 65_536
                {
                    for (i, part) in line.match_indices(&term) {
                        if self.hits.len() >= MAX_MATCHES {
                            self.limit = true;
                            break 'pages;
                        }
                        let a = locations.partition_point(|p| p.0 <= i).saturating_sub(1);
                        let b = locations
                            .partition_point(|p| p.0 < i + part.len())
                            .saturating_sub(1);
                        self.hits.push(Span {
                            start: locations[a].1,
                            end: locations[b].2,
                        })
                    }
                    locations.clear();
                    line.clear()
                }
                next = absolute + 1
            }
            if offset == 0 {
                break;
            }
            s.set_scrollback(offset.saturating_sub(rows as usize));
        }
        s.set_scrollback(saved);
        let end = i32::from(rows) - saved as i32;
        let n = self.hits.partition_point(|v| v.start.0 < end);
        self.active = if n > 0 { n - 1 } else { 0 };
        self.reveal(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_double_triple_and_wide_cells() {
        let mut p = vt100::Parser::new(6, 30, 50);
        p.process("abc 界 def\r\nnext file.rs".as_bytes());
        let s = p.screen_mut();
        let mut g = Grid::default();
        g.press(s, 0, 6, 1, false);
        g.drag(s, 0, 4, true);
        assert_eq!(g.selection(s).as_deref(), Some("界"));
        assert_eq!(g.mark(0, 4, 0, false), Some(Mark::Selection));
        g.press(s, 1, 8, 2, false);
        assert_eq!(g.selection(s).as_deref(), Some("file.rs"));
        g.press(s, 1, 4, 3, false);
        assert_eq!(g.selection(s).as_deref(), Some("next file.rs"));
        g.press(s, 0, 7, 1, false);
        g.drag(s, 1, 4, true);
        assert_eq!(g.selection(s).as_deref(), Some("def\nnext"));
    }
    #[test]
    fn current_match_is_found_in_scrollback_and_wraps() {
        let mut p = vt100::Parser::new(3, 12, 20);
        p.process(b"first hit\r\nx\r\nx\r\nx\r\nThis Hit\r\nmore\r\nend");
        let s = p.screen_mut();
        let mut g = Grid::default();
        g.search(s, "hit", false);
        assert_eq!(g.status(), "2/2");
        assert_eq!(s.scrollback(), 0);
        g.step(s, true);
        assert_eq!(g.status(), "1/2");
        assert!(s.contents().contains("first hit"));
        assert_eq!(g.mark(0, 6, s.scrollback(), true), Some(Mark::Current));
        g.press(s, 0, 6, 1, false);
        s.set_scrollback(0);
        g.drag(s, 0, 4, true);
        assert_eq!(g.selection(s).as_deref(), Some("hit\nx\nx\nx\nThis"));
        assert_eq!(s.scrollback(), 0);
        g.search(s, "Hit", true);
        assert_eq!(g.status(), "1/1");
        g.search(s, "missing", false);
        assert_eq!(g.status(), "0/0");
    }
    #[test]
    fn selection_follows_soft_wraps_and_search_spans_rows() {
        let mut p = vt100::Parser::new(3, 6, 20);
        p.process(b"abcdefghij");
        let s = p.screen_mut();
        let mut g = Grid::default();
        g.press(s, 0, 2, 1, false);
        g.drag(s, 1, 3, true);
        assert_eq!(g.selection(s).as_deref(), Some("cdefghi"));
        g.search(s, "fgh", false);
        assert_eq!(g.status(), "1/1");
        g.clear_selection();
        assert_eq!(g.mark(1, 0, 0, true), Some(Mark::Current));
    }
}
