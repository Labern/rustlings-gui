use crate::course::{Course, File};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

const HISTORY: usize = 1024 * 1024;
const CLEAR: &[u8] = b"\x1b[1;1H\x1b[2J\x1b[3J";

#[derive(Serialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Checking,
    Ready,
    List,
    Reset,
    Welcome,
    Stopped,
}

struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}
struct State {
    pty: Option<Pty>,
    generation: u64,
    revision: u64,
    file_revision: u64,
    size: PtySize,
    file: File,
    bytes: Vec<u8>,
    offset: u64,
    mode: Mode,
    pending: bool,
    selection: Option<String>,
    passed: bool,
    notice: String,
}
pub struct Session {
    pub course: Course,
    exe: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Serialize)]
pub struct Snapshot {
    revision: u64,
    file_revision: u64,
    file: Option<File>,
    cursor: u64,
    output: String,
    clear: bool,
    mode: Mode,
    passed: bool,
    notice: String,
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|v| v == needle)
}

// ConPTY can wrap the last word, move the cursor and redraw a letter before
// the question mark. Only accept a new prompt, never a previous result on resize.
fn conpty_prompt(bytes: &[u8], added: usize) -> bool {
    let start = bytes.len().saturating_sub(added);
    bytes[start..].iter().enumerate().any(|(i, &c)| {
        if c != b'?' {
            return false;
        }
        let end = start + i;
        let tail = &bytes[end.saturating_sub(128)..end];
        if tail.ends_with(b":quit ") {
            return true;
        }
        let footer = tail.rsplit(|&b| b == b'?').next().unwrap_or_default();
        !footer.ends_with(b"\x1b[")
            && contains(footer, b":reset")
            && (contains(footer, b":quit") || contains(footer, b":check all"))
    })
}

impl State {
    fn write(&mut self, input: &[u8]) -> Result<()> {
        let w = &mut self
            .pty
            .as_mut()
            .context("Rustlings stopped. Restart the terminal.")?
            .writer;
        w.write_all(input)?;
        w.flush()?;
        Ok(())
    }
    fn run(&mut self) -> Result<()> {
        if self.mode == Mode::Ready {
            self.write(b"r")?;
            self.mode = Mode::Checking;
            self.pending = false;
            self.passed = false;
        } else {
            // Rustlings ignores keyboard input while compiling. Coalesce saves, then
            // check the most recent one as soon as the previous prompt returns.
            self.pending = true;
        }
        Ok(())
    }
    fn append(&mut self, data: &[u8]) {
        let start = self.bytes.len().saturating_sub(128);
        self.bytes.extend_from_slice(data);
        let tail = &self.bytes[start..];
        if contains(tail, b"\x1b[?1049h") {
            self.mode = Mode::List;
        }
        if contains(tail, b"\x1b[?1049l") || contains(tail, b"Checking the exercise ") {
            self.mode = Mode::Checking;
            self.passed = false;
        }
        if contains(tail, b"Reset (y/n)?") {
            self.mode = Mode::Reset;
        }
        if contains(tail, b"Press ENTER to continue") {
            self.mode = Mode::Welcome;
        }
        // The terminal clears both screen and history before rendering a result.
        // Retain the last frame for a second view opening mid-session.
        let skip = tail
            .windows(CLEAR.len())
            .rposition(|v| v == CLEAR)
            .map(|n| start + n)
            .unwrap_or(0)
            .max(self.bytes.len().saturating_sub(HISTORY));
        if skip > 0 {
            self.bytes.drain(..skip);
            self.offset += skip as u64;
        }
        if self.bytes.ends_with(b":quit ? ")
            || (cfg!(windows) && conpty_prompt(&self.bytes, data.len()))
        {
            self.mode = Mode::Ready;
            self.passed = {
                let result = &self.bytes;
                let marker = b"Current exercise:";
                let current = result.windows(marker.len()).rposition(|w| w == marker);
                let prompt = &result[current.unwrap_or(0)..];
                contains(result, b"Exercise done ") && contains(prompt, b"next")
            };
            if self.pending
                && let Err(e) = self.run()
            {
                self.notice = e.to_string();
            }
        }
        self.revision += 1;
    }
    fn set_file(&mut self, file: File) {
        if file != self.file {
            self.file = file;
            self.file_revision += 1;
            self.revision += 1;
        }
    }
}

impl Session {
    pub fn open(course: Course, exe: PathBuf) -> Result<Arc<Self>> {
        let file = course.read()?;
        let session = Arc::new(Self {
            course,
            exe,
            changed: Condvar::new(),
            state: Mutex::new(State {
                pty: None,
                generation: 0,
                revision: 1,
                file_revision: 1,
                file,
                bytes: vec![],
                offset: 0,
                mode: Mode::Stopped,
                size: PtySize {
                    rows: 36,
                    cols: 76,
                    ..Default::default()
                },
                pending: false,
                selection: None,
                passed: false,
                notice: String::new(),
            }),
        });
        session.restart()?;
        let weak = Arc::downgrade(&session);
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(210));
                let Some(app) = weak.upgrade() else { break };
                app.observe_disk();
            }
        });
        Ok(session)
    }
    pub fn restart(self: &Arc<Self>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        let pair = native_pty_system().openpty(s.size)?;
        let mut cmd = CommandBuilder::new(&self.exe);
        cmd.cwd(&self.course.root);
        // One source of reruns, including atomic replacements made by other editors.
        cmd.arg("--manual-run");
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env_remove("NO_COLOR");
        cmd.env_remove("CARGO_TERM_COLOR");
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        if let Some(mut old) = s.pty.take() {
            let _ = old.killer.kill();
        }
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .context("Could not start Rustlings")?;
        drop(pair.slave);
        s.pty = Some(Pty {
            master: pair.master,
            writer,
            killer: child.clone_killer(),
        });
        s.mode = Mode::Checking;
        s.pending = false;
        s.selection = None;
        s.passed = false;
        s.generation += 1;
        s.revision += 1;
        let generation = s.generation;
        s.offset += s.bytes.len() as u64 + 1;
        s.bytes.clear();
        self.changed.notify_all();
        let weak = Arc::downgrade(self);
        thread::spawn(move || {
            let mut buf = [0u8; 16384];
            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let Some(app) = weak.upgrade() else { break };
                let mut s = app.state.lock().unwrap();
                if s.generation != generation {
                    break;
                }
                #[cfg(windows)]
                if contains(&buf[..n], b"\x1b[6n") {
                    let _ = s.write(b"\x1b[1;1R");
                }
                s.append(&buf[..n]);
                if s.mode == Mode::List
                    && let Some(selection) = s.selection.take()
                    && let Err(e) = s.write(selection.as_bytes())
                {
                    s.notice = e.to_string();
                }
                if s.mode == Mode::Ready
                    && let Ok(file) = app.course.read()
                {
                    s.set_file(file)
                }
                app.changed.notify_all();
            }
            let _ = child.wait();
            if let Some(app) = weak.upgrade() {
                let mut s = app.state.lock().unwrap();
                if generation == s.generation {
                    s.pty = None;
                    s.mode = Mode::Stopped;
                    s.revision += 1;
                    app.changed.notify_all();
                }
            }
        });
        Ok(())
    }

    fn observe_disk(self: &Arc<Self>) {
        let mut s = self.state.lock().unwrap();
        let rev = s.revision;
        match self.course.read() {
            Ok(file) => {
                if !s.notice.is_empty() {
                    s.notice.clear();
                    s.revision += 1;
                }
                let new_exercise = s.file.path != file.path;
                let external_save = !new_exercise && s.file.text != file.text;
                let progress_changed = new_exercise || s.file.done != file.done;
                s.set_file(file);
                if progress_changed && s.mode == Mode::Ready {
                    // A second, already running Rustlings window moved the course.
                    drop(s);
                    let _ = self.restart();
                    return;
                }
                if external_save
                    && s.mode != Mode::Reset
                    && let Err(e) = s.run()
                {
                    s.notice = e.to_string();
                }
            }
            Err(e) => {
                let msg = format!("Cannot read exercise. {e}");
                if msg != s.notice {
                    s.notice = msg;
                    s.revision += 1;
                }
            }
        }
        if rev != s.revision {
            self.changed.notify_all();
        }
    }

    pub fn save(self: &Arc<Self>, path: &str, base: &str, text: &str) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        ensure!(
            !matches!(s.mode, Mode::List | Mode::Reset | Mode::Welcome),
            "Return to the exercise in the terminal before saving."
        );
        let file = self.course.save(path, base, text)?;
        s.set_file(file);
        s.revision += 1;
        if s.mode == Mode::Stopped {
            drop(s);
            self.restart()?;
        } else {
            s.run()?;
            self.changed.notify_all();
        }
        Ok(())
    }

    // Rustlings owns its progress file. Use its list and search controls so that
    // opening another exercise never marks the current exercise as completed.
    pub fn jump(&self, index: usize, from: &str) -> Result<()> {
        let lesson = self.course.lessons.get(index).context("Unknown exercise")?;
        let mut s = self.state.lock().unwrap();
        ensure!(
            s.mode == Mode::Ready,
            "Return to the exercise before switching."
        );
        ensure!(
            s.file.path == from,
            "The current exercise changed. Please choose again."
        );
        if s.file.path == lesson.path {
            return Ok(());
        }
        let name = &lesson.name;
        ensure!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
            "Invalid exercise name"
        );
        let selection = if self.course.lessons[..index]
            .iter()
            .any(|l| l.name.contains(name))
        {
            format!("g{}c", "j".repeat(index))
        } else {
            format!("/{name}\rc")
        };
        s.write(b"l")?;
        s.selection = Some(selection);
        s.mode = Mode::Checking;
        s.passed = false;
        s.revision += 1;
        self.changed.notify_all();
        Ok(())
    }

    pub fn input(&self, key: &str) -> Result<()> {
        ensure!(key.len() <= 512, "Paste code into the editor on the right.");
        let mut s = self.state.lock().unwrap();
        if s.mode == Mode::Ready && matches!(key, "r" | "c" | "l" | "x" | "q" | "h" | "n") {
            if key == "n" && !s.passed {
                return Ok(());
            }
            s.mode = if key == "l" {
                Mode::List
            } else {
                Mode::Checking
            };
        }
        s.write(key.as_bytes())?;
        s.revision += 1;
        self.changed.notify_all();
        Ok(())
    }
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        let size = PtySize {
            cols: cols.clamp(24, 360),
            rows: rows.clamp(6, 180),
            ..Default::default()
        };
        if s.size != size {
            if let Some(pty) = &s.pty {
                pty.master.resize(size)?;
            }
            s.size = size;
        }
        Ok(())
    }

    pub fn poll(&self, revision: u64, file_revision: u64, cursor: u64) -> Snapshot {
        let lock = self.state.lock().unwrap();
        let (s, _) = self
            .changed
            .wait_timeout_while(lock, Duration::from_secs(12), |s| s.revision == revision)
            .unwrap();
        let end = s.offset + s.bytes.len() as u64;
        let clear = cursor < s.offset || cursor > end || revision == 0;
        let start = if clear {
            0
        } else {
            (cursor - s.offset) as usize
        };
        Snapshot {
            revision: s.revision,
            file_revision: s.file_revision,
            file: (file_revision != s.file_revision || revision == 0).then(|| s.file.clone()),
            cursor: end,
            output: STANDARD.encode(&s.bytes[start..]),
            clear,
            mode: s.mode,
            passed: s.passed,
            notice: s.notice.clone(),
        }
    }

    pub fn solution(&self) -> Result<String> {
        let s = self.state.lock().unwrap();
        ensure!(
            s.passed && s.mode == Mode::Ready,
            "Finish the exercise to see the solution."
        );
        self.course.solution()
    }
    pub fn current_path(&self) -> Result<PathBuf> {
        Ok(self.course.root.join(self.course.read()?.path))
    }
    pub fn stop(&self) {
        let mut s = self.state.lock().unwrap();
        if let Some(mut pty) = s.pty.take() {
            // The PTY runs in its own session. Interrupt any foreground Cargo job too.
            let _ = pty.writer.write_all(&[3]);
            let _ = pty.killer.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::conpty_prompt;

    #[test]
    fn windows_prompt_survives_wrapping_and_partial_reads() {
        // A 56-column WebView2 terminal redraws the last "t" in "quit".
        let wrapped = b"\x1b[1mc\x1b[22m:check all / \x1b[1mx\x1b[22m:reset / \x1b[1mq\x1b[22m:quit\r\n\x1b[26;56Ht ?\x1b[1C";
        for split in 0..=wrapped.len() {
            let before = conpty_prompt(&wrapped[..split], split);
            let after = conpty_prompt(wrapped, wrapped.len() - split);
            assert_ne!(before, after, "prompt must trigger once at split {split}");
        }
        assert!(conpty_prompt(b":quit ?\x1b[1C", 6));
        assert!(conpty_prompt(b":check all / x:reset / q:qu\r\nit ?", 3));
        assert!(!conpty_prompt(b":quit ? Reset (y/n)?", 12));
        assert!(!conpty_prompt(b":reset / q:quit\x1b[?25h", 5));
    }
}
