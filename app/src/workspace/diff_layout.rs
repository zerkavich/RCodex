//! Presentation rows point into the unchanged unified patch. The editor,
//! clipboard, find bar and Git actions all retain their original line numbers.
use super::review::{File, Kind, Line, Patch};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Auto,
    Unified,
    Split,
}
impl Mode {
    pub fn split(self, width: f32, file: &File) -> bool {
        match self {
            Self::Auto => width >= 700. && file.added > 0 && file.removed > 0,
            Self::Unified => false,
            Self::Split => true,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub cell_width: usize,
    pub width: usize,
    pub mode: Mode,
    pub wrap: bool,
    pub symbols: bool,
    pub skip_generated: bool,
}
impl Settings {
    fn columns(&self, split: bool, gutters: usize) -> usize {
        if !self.wrap {
            return usize::MAX;
        }
        let width = if split { self.width / 2 } else { self.width };
        let gutter = if width < 430 { 30 } else { 41 };
        let available = width.saturating_sub(20 + gutters * gutter);
        (available.saturating_mul(100) / self.cell_width.max(1)).max(8)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub line: usize,
    pub range: Range<usize>,
    pub first: bool,
}
impl Piece {
    pub fn matches(&self, line: usize, byte: usize) -> bool {
        self.line == line && (self.range.contains(&byte) || self.first && byte < self.range.start)
    }
}
#[derive(Debug, Clone)]
pub enum Cells {
    Header,
    Single(Piece),
    Pair(Option<Piece>, Option<Piece>),
}
#[derive(Debug, Clone)]
pub struct Row {
    pub file: usize,
    pub cells: Cells,
}
impl Row {
    pub fn matches(&self, file: usize, line: usize, byte: usize) -> bool {
        self.file == file
            && match &self.cells {
                Cells::Header => false,
                Cells::Single(piece) => piece.matches(line, byte),
                Cells::Pair(old, new) => {
                    old.as_ref().is_some_and(|p| p.matches(line, byte))
                        || new.as_ref().is_some_and(|p| p.matches(line, byte))
                }
            }
    }
}
pub fn generated(path: &str) -> bool {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    let name = normalized.rsplit('/').next().unwrap_or_default();
    matches!(
        name,
        "package-lock.json"
            | "pnpm-lock.yaml"
            | "go.sum"
            | "yarn.lock"
            | "cargo.lock"
            | "poetry.lock"
            | "bun.lock"
            | "composer.lock"
            | "gemfile.lock"
            | "uv.lock"
    ) || [
        ".min.js", ".min.css", ".js.map", ".css.map", ".g.cs", ".pb.go",
    ]
    .iter()
    .any(|suffix| name.ends_with(suffix))
        || name.contains(".generated.")
        || normalized
            .split('/')
            .any(|dir| matches!(dir, "node_modules" | "__generated__"))
}

fn pieces(index: usize, line: &Line, columns: usize, symbols: bool) -> Vec<Piece> {
    let code = matches!(line.kind, Kind::Added | Kind::Removed | Kind::Context);
    let skip = usize::from(code && !symbols && !line.text.is_empty());
    let text = &line.text;
    let len = text.len();
    if len <= columns {
        return vec![Piece {
            line: index,
            range: skip..len,
            first: true,
        }];
    }
    let mut out = vec![];
    let mut start = skip;
    let mut used = 0;
    for (i, s) in text[skip..].grapheme_indices(true) {
        let pos = skip + i;
        let width = s.width().max(1);
        if pos > start && used + width > columns {
            out.push(Piece {
                line: index,
                range: start..pos,
                first: out.is_empty(),
            });
            start = pos;
            used = 0
        }
        used += width
    }
    out.push(Piece {
        line: index,
        range: start..len,
        first: out.is_empty(),
    });
    out
}
const MAX_ROWS: usize = 262144;
#[derive(Debug, Default)]
pub struct Layout {
    pub rows: Vec<Row>,
    pub partial: bool,
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}
impl Layout {
    pub fn make(patch: &Patch, options: Settings, folded: &HashSet<String>) -> Self {
        let mut plan = Self::default();
        for (index, file) in patch.files.iter().enumerate() {
            if options.skip_generated && generated(&file.path) {
                continue;
            }
            plan.files += 1;
            plan.added += file.added;
            plan.removed += file.removed;
            plan.push(index, Cells::Header);
            if folded.contains(&file.path) || plan.partial {
                continue;
            }
            let split = options.mode.split(options.width as f32, file);
            let cols = options.columns(true, 1);
            let mut i = 0;
            while i < file.lines.len() && !plan.partial {
                let line = &file.lines[i];
                if !split || matches!(line.kind, Kind::Hunk | Kind::Notice) {
                    let columns = options.columns(
                        false,
                        if matches!(line.kind, Kind::Notice | Kind::Hunk) {
                            0
                        } else {
                            2
                        },
                    );
                    for part in pieces(i, line, columns, options.symbols) {
                        plan.push(index, Cells::Single(part))
                    }
                    i += 1;
                } else if line.kind == Kind::Context {
                    for part in pieces(i, line, cols, options.symbols) {
                        plan.push(index, Cells::Pair(Some(part.clone()), Some(part)))
                    }
                    i += 1;
                } else {
                    // Pair removed and added runs within this hunk only.
                    // Pad the shorter run without inventing a line number.
                    let before = i;
                    while i < file.lines.len() && file.lines[i].kind == Kind::Removed {
                        i += 1
                    }
                    let after = i;
                    while i < file.lines.len() && file.lines[i].kind == Kind::Added {
                        i += 1
                    }
                    let count = (after - before).max(i - after);
                    let fragments = |l: usize| pieces(l, &file.lines[l], cols, options.symbols);
                    for n in 0..count {
                        if plan.partial {
                            break;
                        }
                        let old = if before + n < after {
                            fragments(before + n)
                        } else {
                            Vec::new()
                        };
                        let new = if after + n < i {
                            fragments(after + n)
                        } else {
                            Vec::new()
                        };
                        for row in 0..old.len().max(new.len()) {
                            plan.push(
                                index,
                                Cells::Pair(old.get(row).cloned(), new.get(row).cloned()),
                            )
                        }
                    }
                }
            }
        }
        plan
    }
    fn push(&mut self, file: usize, cells: Cells) {
        if self.rows.len() >= MAX_ROWS {
            self.partial = true;
            return;
        }
        self.rows.push(Row { file, cells })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Patch {
        Patch::parse("diff --git a/lib.rs b/lib.rs\n@@ -2,3 +2,2 @@\n context\n-before\n-removed\n+after\n@@ -70,0 +69,1 @@\n+extra\ndiff --git a/Cargo.lock b/Cargo.lock\n@@ -0,0 +1,1 @@\n+one".into())
    }
    fn prefs() -> Settings {
        Settings {
            cell_width: 700,
            width: 900,
            mode: Mode::Auto,
            wrap: true,
            symbols: true,
            skip_generated: false,
        }
    }
    #[test]
    fn split_aligns_asymmetric_runs_and_keeps_one_sided_files_unified() {
        let patch = example();
        let options = prefs();
        let plan = Layout::make(&patch, options, &HashSet::new());
        assert_eq!((plan.files, plan.added, plan.removed), (2, 3, 2));
        assert!(matches!(plan.rows[0].cells, Cells::Header));
        assert!(matches!(&plan.rows[2].cells,Cells::Pair(Some(a),Some(b)) if a==b));
        assert!(matches!(&plan.rows[3].cells,Cells::Pair(Some(a),Some(b)) if a.line==2&&b.line==4));
        assert!(matches!(plan.rows[4].cells, Cells::Pair(Some(_), None)));
        assert!(matches!(plan.rows[6].cells, Cells::Pair(None, Some(_))));
        assert!(matches!(plan.rows[9].cells, Cells::Single(_)));
        let narrow = Layout::make(
            &patch,
            Settings {
                width: 489,
                ..options
            },
            &HashSet::new(),
        );
        assert!(
            !narrow
                .rows
                .iter()
                .any(|r| matches!(r.cells, Cells::Pair(..)))
        );
        let collapsed = Layout::make(
            &patch,
            Settings {
                skip_generated: true,
                ..options
            },
            &HashSet::from(["lib.rs".into()]),
        );
        assert_eq!((collapsed.rows.len(), collapsed.files), (1, 1));
    }
    #[test]
    fn wrapping_preserves_graphemes_and_original_byte_offsets() {
        let source = "a\u{301} عرَبِي 👩🏽‍💻 hello🌙世界 ".repeat(21);
        let line = Line {
            kind: Kind::Added,
            left: None,
            right: Some(1),
            text: format!("+{source}"),
        };
        let parts = pieces(9, &line, 11, false);
        assert!(parts.len() > 10);
        let boundaries = line
            .text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .collect::<HashSet<_>>();
        assert!(parts.iter().all(|p| boundaries.contains(&p.range.start)));
        assert_eq!(
            parts
                .iter()
                .map(|p| &line.text[p.range.clone()])
                .collect::<String>(),
            source
        );
        for (offset, _) in line.text.char_indices() {
            assert_eq!(parts.iter().filter(|p| p.matches(9, offset)).count(), 1)
        }
    }
}
