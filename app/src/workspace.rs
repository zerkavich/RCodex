use crate::transport::{DATA, DEFAULT_PROJECT, hidden};
pub mod artifact_preview;
pub mod diff_layout;
pub mod git;
pub mod resources;
pub mod review;
use anyhow::{Result, bail};
use async_channel::Receiver;
use gpui::Keystroke;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize};
pub use review::Review;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    thread,
};
pub mod document;
pub mod links;
pub mod preview;
pub mod terminal_text;
pub mod tree;

// ConPTY and PSReadLine request device attributes and the cursor position
// while initializing. Reply to those queries only, never to clipboard OSCs.
#[derive(Default)]
pub struct Replies(Vec<u8>);
impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        prefix: Option<u8>,
        _: Option<u8>,
        args: &[&[u16]],
        op: char,
    ) {
        let code = args
            .first()
            .and_then(|a| a.first())
            .copied()
            .unwrap_or_default();
        if self.0.len() > 2048 {
            return;
        }
        match (prefix, code, op) {
            (None, 6, 'n') => {
                let (row, col) = screen.cursor_position();
                self.0
                    .extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes())
            }
            (None, 5, 'n') => self.0.extend_from_slice(b"\x1b[0n"),
            (None, 0, 'c') => self.0.extend_from_slice(b"\x1b[?1;2c"),
            (Some(b'>'), 0, 'c') => self.0.extend_from_slice(b"\x1b[>0;1;0c"),
            _ => {}
        }
    }
}

pub struct Terminal {
    child: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    pub grid: terminal_text::Grid,
    pub parser: vt100::Parser<Replies>,
    pub closed: bool,
    pub cwd: String,
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}
impl Terminal {
    pub fn start(cwd: &str) -> Result<(Self, Receiver<Vec<u8>>)> {
        let cwd = if cwd.is_empty() { DEFAULT_PROJECT } else { cwd };
        if !Path::new(cwd).is_dir() {
            bail!("The working folder doesn't exist.")
        }
        let size = PtySize {
            rows: 32,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = portable_pty::native_pty_system().openpty(size)?;
        let pwsh = Path::new(r"C:\Program Files\PowerShell\7\pwsh.exe");
        let mut cmd = CommandBuilder::new(if pwsh.is_file() {
            pwsh
        } else {
            Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        });
        cmd.args(["-NoLogo", "-NoProfile"]);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("TMP", format!(r"{DATA}\tmp"));
        cmd.env("TEMP", format!(r"{DATA}\tmp"));
        let child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let (tx, rx) = async_channel::bounded(128);
        thread::spawn(move || {
            let mut buf = [0u8; 16384];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send_blocking(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok((
            Self {
                child,
                master: pair.master,
                writer,
                grid: Default::default(),
                parser: vt100::Parser::new_with_callbacks(
                    size.rows,
                    size.cols,
                    5000,
                    Replies::default(),
                ),
                closed: false,
                cwd: cwd.into(),
            },
            rx,
        ))
    }
    pub fn process(&mut self, bytes: &[u8]) {
        self.grid.reset();
        self.parser.process(bytes);
        let replies = std::mem::take(&mut self.parser.callbacks_mut().0);
        if !replies.is_empty()
            && (self.writer.write_all(&replies).is_err() || self.writer.flush().is_err())
        {
            self.closed = true
        }
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.clamp(2, 240);
        let cols = cols.clamp(12, 360);
        if self.parser.screen().size() == (rows, cols) {
            return;
        }
        if self
            .master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .is_ok()
        {
            self.grid.reset();
            self.parser.screen_mut().set_size(rows, cols)
        }
    }
    pub fn push(&mut self, data: &[u8]) {
        self.grid.clear_selection();
        self.parser.screen_mut().set_scrollback(0);
        if self.writer.write_all(data).is_err() || self.writer.flush().is_err() {
            self.closed = true
        }
    }
    pub fn scroll(&mut self, lines: isize) {
        let current = self.parser.screen().scrollback();
        self.parser
            .screen_mut()
            .set_scrollback(current.saturating_add_signed(lines))
    }
    pub fn key(&mut self, k: &Keystroke) -> bool {
        let key = k.key.as_str();
        let escape = match key {
            "enter" => "\r",
            "backspace" => "\x7f",
            "escape" => "\x1b",
            "tab" if k.modifiers.shift => "\x1b[Z",
            "tab" => "\t",
            "space" => " ",
            "up" => "\x1b[A",
            "down" => "\x1b[B",
            "right" => "\x1b[C",
            "left" => "\x1b[D",
            "home" => "\x1b[H",
            "end" => "\x1b[F",
            "delete" => "\x1b[3~",
            "pageup" => "\x1b[5~",
            "pagedown" => "\x1b[6~",
            _ => "",
        };
        if k.modifiers.control && key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() {
            self.push(&[key.as_bytes()[0] & 31]);
            return true;
        }
        if !escape.is_empty() {
            self.push(escape.as_bytes());
            return true;
        }
        if let Some(txt) = &k.key_char {
            self.push(txt.as_bytes());
            return true;
        }
        false
    }
}
pub fn ansi(c: vt100::Color) -> u32 {
    const BASIC: [u32; 16] = [
        0x202020, 0xe57272, 0x85d38c, 0xe9d384, 0x7ea5f5, 0xd699ed, 0x7cd9e6, 0xdadada, 0x8d8d8d,
        0xff9999, 0xa7e3ae, 0xffea9c, 0xa2c7ff, 0xeec0ff, 0xa6faff, 0xffffff,
    ];
    match c {
        vt100::Color::Default => 0xe0e0e0,
        vt100::Color::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
        vt100::Color::Idx(i) if i < 16 => BASIC[i as usize],
        vt100::Color::Idx(i) if i >= 232 => (8 + (i as u32 - 232) * 10) * 0x10101,
        vt100::Color::Idx(i) => {
            let n = i - 16;
            let ch = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
            u32::from_be_bytes([0, ch(n / 36), ch(n / 6 % 6), ch(n % 6)])
        }
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub dir: bool,
    pub path: PathBuf,
    pub name: String,
}
pub fn browse(root: &Path, path: &Path) -> Result<Vec<Entry>> {
    if !path.canonicalize()?.starts_with(root.canonicalize()?) {
        bail!("Choose a folder inside the project.")
    }
    let mut entries: Vec<Entry> = fs::read_dir(path)?
        .flatten()
        .filter_map(|e| {
            let ty = e.file_type().ok()?;
            if ty.is_symlink() || !tree::include(&e.path()) {
                return None;
            }
            let name = e.file_name().to_string_lossy().to_string();
            Some(Entry {
                dir: ty.is_dir(),
                path: e.path(),
                name,
            })
        })
        .take(1000)
        .collect();
    entries.sort_by_cached_key(|e| (!e.dir, e.name.to_lowercase()));
    Ok(entries)
}

#[cfg(test)]
mod protocol_tests {
    use super::Replies;
    #[test]
    fn cursor_query_round_trip_and_no_clipboard_access() {
        let mut parser = vt100::Parser::new_with_callbacks(30, 80, 10, Replies::default());
        parser.process(b"\x1b[4;7H\x1b[6");
        parser.process(b"n\x1b]52;c;?\x07");
        assert_eq!(parser.callbacks().0, b"\x1b[4;7R");
    }
}
