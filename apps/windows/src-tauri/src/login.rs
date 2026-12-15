//! In-app sign-in: `haryx ai login [slot]` runs on a pseudo-terminal the app owns (ConPTY on Windows)
//! and its own window shows the sign-in link, the live status and a field for the code the sign-in
//! page shows. The macOS app does the same (`LoginSession.swift`, `LoginTranscript.swift`).
//!
//! Claude Code's sign-in reads the pasted code in raw mode, so pipes do not work: it needs a terminal.
//!
//! The same runs back the install window (`install.rs`): a tool's installer on its own terminal,
//! its output live, a field for an answer it asks for, and Cancel.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::install::{self, Tool};
use crate::job::Job;
use crate::screen::clean;
use crate::state::AppState;

/// Wide enough that the sign-in link is never wrapped across lines.
pub(crate) const COLUMNS: u16 = 1000;
pub(crate) const ROWS: u16 = 50;
/// Time for the last output to drain after the child exits, before judging it.
const DRAIN: Duration = Duration::from_millis(300);
/// The pause between a typed line and its Return. Claude Code reads a long burst of input (a
/// pasted sign-in code is ~90 characters) as a paste, and a Return inside a paste does not
/// submit; sent on its own after the text, it is a key press and does.
pub const ENTER_DELAY: Duration = Duration::from_millis(250);
/// Raw output kept per run. Sign-in prints a few lines; this only bounds a run left spinning.
const MAX_RAW: usize = 256 * 1024;

// ----------------------------------------------------------------------------------- transcript

/// What a run printed, cleaned for display, plus what the sign-in window needs from it.
///
/// Output arrives in arbitrary chunks (an escape sequence or a UTF-8 character can be split across
/// two), so the raw bytes are kept and the whole transcript is cleaned again on every append.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Transcript {
    raw: Vec<u8>,
    text: String,
}

impl Transcript {
    pub fn append(&mut self, chunk: &[u8]) {
        self.raw.extend_from_slice(chunk);
        if self.raw.len() > MAX_RAW {
            self.raw.drain(..self.raw.len() - MAX_RAW / 2);
        }
        self.text = clean(&String::from_utf8_lossy(&self.raw));
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The last sign-in link printed (`claude auth login` prints one when the browser may not open).
    pub fn url(&self) -> Option<&str> {
        let start = self.text.rfind("https://")?;
        let rest = &self.text[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(rest.len());
        (end > "https://".len()).then(|| &rest[..end])
    }

    /// The last setup token `claude setup-token` printed. Read from the raw output: Claude Code may
    /// clear and repaint its screen after printing it, which leaves it out of the cleaned text.
    pub fn setup_token(&self) -> Option<String> {
        // Any setup-token generation (`sk-ant-oat01-…` today): `sk-ant-oat`, two digits, `-`.
        const PREFIX: &str = "sk-ant-oat";
        let raw = String::from_utf8_lossy(&self.raw);
        let start = raw.rfind(PREFIX)?;
        let token: String = raw[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        let rest = &token.as_bytes()[PREFIX.len()..];
        let shaped = rest.len() > 3 && rest[..2].iter().all(u8::is_ascii_digit) && rest[2] == b'-';
        shaped.then_some(token)
    }

    /// Claude Code asks for the code the sign-in page shows when it cannot receive it by itself;
    /// Antigravity CLI asks for "the authorization code".
    pub fn awaiting_code(&self) -> bool {
        let line = self.last_line().to_lowercase();
        line.contains("paste code") || line.contains("authorization code")
    }

    /// A yes/no question (haryx asks before replacing an occupied slot).
    pub fn awaiting_answer(&self) -> bool {
        self.last_line().contains("[y/N]")
    }

    /// The last non-empty line, trimmed.
    pub fn last_line(&self) -> &str {
        self.text
            .split('\n')
            .rfind(|l| !l.is_empty())
            .map_or("", |l| l.trim())
    }

    fn lines(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.text
            .split('\n')
            .map(str::trim)
            .filter(|l| !l.is_empty())
    }

    /// The line to show when the run failed: haryx's `Error:` line, else the last line printed.
    pub fn failure_message(&self) -> String {
        if let Some(error) = self.lines().rev().find(|l| l.starts_with("Error:")) {
            return error["Error:".len()..].trim().to_string();
        }
        self.lines()
            .next_back()
            .unwrap_or("Sign-in did not finish.")
            .to_string()
    }

    /// The line haryx printed on success ("Signed in Account 3: …" / "Added Account 4: …" /
    /// "Replaced the setup token in Account 5; …").
    pub fn success_message(&self) -> Option<&str> {
        self.lines().rev().find(|l| {
            l.starts_with("Signed in")
                || l.starts_with("Added")
                || l.starts_with("Replaced")
                || l.starts_with("Updated credentials")
        })
    }
}

/// The cursor-position query (DSR 6). ConPTY sends it when the console starts and holds back the
/// child's output until the terminal answers, so an unanswered query hangs the run.
const CURSOR_QUERY: &[u8] = b"\x1b[6n";
/// The answer: the cursor is at row 1, column 1.
const CURSOR_REPLY: &[u8] = b"\x1b[1;1R";

/// Finds cursor-position queries in the output, including one split across two reads.
#[derive(Debug, Clone, Default)]
struct CursorQueries {
    /// The last bytes of the previous chunk, too short to hold a whole query.
    tail: Vec<u8>,
}

impl CursorQueries {
    /// How many queries `chunk` completes.
    fn count(&mut self, chunk: &[u8]) -> usize {
        let joined = [self.tail.as_slice(), chunk].concat();
        let found = joined
            .windows(CURSOR_QUERY.len())
            .filter(|w| *w == CURSOR_QUERY)
            .count();
        // Too short to hold a whole query, so nothing counted here is counted again.
        let keep = joined.len().min(CURSOR_QUERY.len() - 1);
        self.tail = joined[joined.len() - keep..].to_vec();
        found
    }
}

// ------------------------------------------------------------------------------------- session

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl Phase {
    /// The name the windows read (`LoginView.state`).
    pub fn name(self) -> &'static str {
        match self {
            Phase::Running => "running",
            Phase::Succeeded => "succeeded",
            Phase::Failed => "failed",
            Phase::Cancelled => "cancelled",
        }
    }
}

/// One run's state, driven by its output and its exit. The outcome's message is read from the
/// transcript each time, so output that drains after the exit still reaches it.
#[derive(Debug, Clone)]
pub struct Session {
    pub title: String,
    pub slot: Option<u32>,
    pub transcript: Transcript,
    pub phase: Phase,
    /// The tool an install run installs; `None` for sign-in and setup-token runs.
    pub install: Option<Tool>,
    /// The child's exit code, once it exited and it could be read.
    pub exit_code: Option<u32>,
    /// An Antigravity sign-in (`haryx ai --provider antigravity login N --until-signed-in`).
    pub antigravity: bool,
    /// Antigravity CLI's login-method menu was answered (Return, for Google OAuth).
    menu_answered: bool,
    cursor_queries: CursorQueries,
}

/// What the sign-in and install windows draw (`LoginView` in `src/lib/types.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: u64,
    pub title: String,
    /// `running`, `succeeded`, `failed` or `cancelled`.
    pub state: &'static str,
    pub message: Option<String>,
    pub text: String,
    pub url: Option<String>,
    pub awaiting_code: bool,
    pub awaiting_answer: bool,
    /// The setup token the run printed (`claude setup-token` runs only).
    pub token: Option<String>,
    /// The tool an install run installs; `None` for a sign-in or setup-token run.
    pub install: Option<Tool>,
    /// An Antigravity sign-in, whose window speaks of Antigravity CLI, not Claude Code.
    pub antigravity: bool,
}

impl Session {
    pub fn new(title: String, slot: Option<u32>) -> Self {
        Session {
            title,
            slot,
            transcript: Transcript::default(),
            phase: Phase::Running,
            install: None,
            exit_code: None,
            antigravity: false,
            menu_answered: false,
            cursor_queries: CursorQueries::default(),
        }
    }

    /// An Antigravity sign-in of account `num`.
    pub fn antigravity_sign_in(title: String, num: u32) -> Self {
        Session {
            antigravity: true,
            ..Session::new(title, Some(num))
        }
    }

    /// True once, when an Antigravity sign-in first shows Antigravity CLI's login-method menu:
    /// the run then needs Return, which picks the first method, Google OAuth.
    pub fn take_menu_return(&mut self) -> bool {
        let due = self.antigravity
            && !self.menu_answered
            && self.phase == Phase::Running
            && self.transcript.text().contains(LOGIN_METHOD_MENU);
        self.menu_answered |= due;
        due
    }

    /// An install run of `tool`.
    pub fn installing(tool: Tool) -> Self {
        Session {
            install: Some(tool.clone()),
            ..Session::new(tool.title(), None)
        }
    }

    /// Record `chunk`. Returns how many cursor-position queries it completes: each needs
    /// [`CURSOR_REPLY`] written back to the terminal.
    pub fn output(&mut self, chunk: &[u8]) -> usize {
        self.transcript.append(chunk);
        self.cursor_queries.count(chunk)
    }

    /// The child exited with `code` (when it could be read). A run already cancelled stays
    /// cancelled.
    pub fn exited_with(&mut self, success: bool, code: Option<u32>) {
        self.exit_code = code;
        self.exited(success);
    }

    /// The child exited. A run already cancelled stays cancelled.
    pub fn exited(&mut self, success: bool) {
        if self.phase == Phase::Running {
            self.phase = if success {
                Phase::Succeeded
            } else {
                Phase::Failed
            };
        }
    }

    /// Returns whether the run was still going (and so needs killing).
    pub fn cancel(&mut self) -> bool {
        let running = self.phase == Phase::Running;
        if running {
            self.phase = Phase::Cancelled;
        }
        running
    }

    /// Return alone (Claude Code's "Press Enter to retry"), only while running.
    pub fn enter_key(&self) -> Option<&'static str> {
        (self.phase == Phase::Running).then_some("\r")
    }

    /// The text of a typed line, writable only while running. Its Return is sent separately,
    /// after [`ENTER_DELAY`].
    pub fn input_line(&self, line: &str) -> Option<String> {
        let line = line.trim_matches(['\r', '\n']);
        (self.phase == Phase::Running && !line.trim().is_empty()).then(|| line.to_string())
    }

    pub fn view(&self, id: u64) -> View {
        if let Some(tool) = self.install.clone() {
            return self.install_view(id, tool);
        }
        let t = &self.transcript;
        let message = match self.phase {
            Phase::Running => None,
            Phase::Succeeded => Some(
                t.success_message()
                    .unwrap_or("Nothing was changed.")
                    .to_string(),
            ),
            Phase::Failed => Some(t.failure_message()),
            Phase::Cancelled => Some("Sign-in cancelled. Nothing was changed.".to_string()),
        };
        View {
            id,
            title: self.title.clone(),
            state: self.phase.name(),
            message,
            text: t.text().to_string(),
            url: t.url().map(str::to_string),
            awaiting_code: self.phase == Phase::Running && t.awaiting_code(),
            awaiting_answer: self.phase == Phase::Running && t.awaiting_answer(),
            token: t.setup_token(),
            install: None,
            antigravity: self.antigravity,
        }
    }

    /// An install run's view: its output and outcome, nothing sign-in specific.
    fn install_view(&self, id: u64, tool: Tool) -> View {
        let message = match self.phase {
            Phase::Running => None,
            Phase::Succeeded => Some(tool.succeeded_message()),
            Phase::Failed => Some(install::failed_message(self.exit_code)),
            Phase::Cancelled => Some(install::CANCELLED_MESSAGE.to_string()),
        };
        View {
            id,
            title: self.title.clone(),
            state: self.phase.name(),
            message,
            text: self.transcript.text().to_string(),
            url: None,
            awaiting_code: false,
            awaiting_answer: false,
            token: None,
            install: Some(tool),
            antigravity: false,
        }
    }
}

/// `haryx` arguments for a sign-in: again into `slot`, or a new account.
pub fn login_args(slot: Option<u32>) -> Vec<String> {
    let mut args = vec!["ai".to_string(), "login".to_string()];
    args.extend(slot.map(|n| n.to_string()));
    args
}

/// Antigravity CLI's first screen when signed out: "Select login method: > 1. Google OAuth …".
const LOGIN_METHOD_MENU: &str = "Select login method";

/// `haryx ai --provider antigravity login N --until-signed-in`: Antigravity CLI in account `num`'s
/// profile, ended by haryx once the Google sign-in is saved.
pub fn antigravity_login_args(num: u32) -> Vec<String> {
    ["ai", "--provider", "antigravity", "login"]
        .into_iter()
        .map(String::from)
        .chain([num.to_string(), "--until-signed-in".to_string()])
        .collect()
}

// -------------------------------------------------------------------------------------- runtime

/// What a run is for, which decides where its updates go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `haryx ai login [slot]`, in a sign-in window of its own.
    Login,
    /// `claude setup-token`, shown inside the dashboard's Add Setup Token dialog.
    SetupToken,
    /// A tool's installer (`install.rs`), in an install window of its own.
    Install,
    /// `haryx ai --provider antigravity login N --until-signed-in`, in a sign-in window.
    AntigravityLogin,
}

/// The event every window hears when an Antigravity sign-in succeeded, with haryx's success line,
/// so the dashboard reloads the Antigravity accounts and says so.
const ANTIGRAVITY_SIGNED_IN_EVENT: &str = "antigravity-signed-in";

/// The event every window hears when an install succeeded, with the tool's name (`claude`,
/// `gemini` or `antigravity`), so the dashboard re-checks it.
const INSTALLED_EVENT: &str = "installed";

/// The event the dashboard's Add Setup Token dialog listens on.
const SETUP_TOKEN_EVENT: &str = "setup-token";

/// A live run: its state plus the pty ends. Dropping it closes the terminal.
struct Run {
    kind: Kind,
    session: Session,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// Holds the child's whole process tree on Windows; dropping it ends the tree.
    job: Option<Job>,
    /// Closed after the child exits: on Windows the reader sees EOF only once the pseudoconsole closes.
    master: Option<Box<dyn MasterPty + Send>>,
}

/// Every sign-in, setup-token and install run, by id.
#[derive(Default)]
pub struct Logins {
    runs: Mutex<HashMap<u64, Run>>,
    next: Mutex<u64>,
}

impl Logins {
    fn runs(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Run>> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn view(&self, id: u64) -> Option<View> {
        self.runs().get(&id).map(|r| r.session.view(id))
    }

    /// Type `line` into the run; its Return follows from [`send_line`], after [`ENTER_DELAY`].
    fn type_text(&self, id: u64, line: &str) -> Result<(), String> {
        let mut runs = self.runs();
        let run = runs.get_mut(&id).ok_or("this run has ended")?;
        let (ended, sent) = match run.kind {
            Kind::Install => ("this install is not running", "the answer"),
            Kind::Login | Kind::SetupToken | Kind::AntigravityLogin => {
                ("this sign-in is not waiting for input", "the code")
            }
        };
        let text = run.session.input_line(line).ok_or(ended)?;
        run.writer
            .write_all(text.as_bytes())
            .and_then(|()| run.writer.flush())
            .map_err(|e| format!("could not send {sent}: {e}"))
    }

    /// Press Return in the run.
    pub fn enter(&self, id: u64) -> Result<(), String> {
        let mut runs = self.runs();
        let run = runs.get_mut(&id).ok_or("this run has ended")?;
        let key = run.session.enter_key().ok_or("this run has ended")?;
        run.writer
            .write_all(key.as_bytes())
            .and_then(|()| run.writer.flush())
            .map_err(|e| format!("could not press Return: {e}"))
    }

    pub fn cancel(&self, id: u64) {
        if let Some(run) = self.runs().get_mut(&id)
            && run.session.cancel()
        {
            run.job = None; // ends the child's own children too
            let _ = run.killer.kill();
        }
    }

    /// Cancel a run and forget it, once nothing shows it any more.
    pub fn dispose(&self, id: u64) {
        self.cancel(id);
        let run = self.runs().remove(&id);
        std::thread::spawn(move || drop(run)); // closing a pseudoconsole waits for its output
    }

    /// The sign-in link the run printed, if it is one to open.
    pub fn url(&self, id: u64) -> Option<String> {
        let runs = self.runs();
        let url = runs.get(&id)?.session.transcript.url()?;
        url.starts_with("https://").then(|| url.to_string())
    }
}

/// Type a line (a pasted code, a y/n answer) into the run, then press Return on its own after
/// [`ENTER_DELAY`], off the caller's thread. A Return that cannot be sent leaves the line typed and
/// waiting, as a terminal would.
pub fn send_line(app: &AppHandle, id: u64, line: &str) -> Result<(), String> {
    app.state::<Logins>().type_text(id, line)?;
    press_return_soon(app, id);
    Ok(())
}

fn window_label(id: u64) -> String {
    format!("login-{id}")
}

/// Start `haryx ai login [slot]` on a pseudo-terminal and open its window. A sign-in still running
/// for the same slot is brought forward instead.
pub fn start(app: &AppHandle, slot: Option<u32>, title: String) -> Result<u64, String> {
    let logins = app.state::<Logins>();
    let existing = logins
        .runs()
        .iter()
        .find(|(_, r)| {
            r.kind == Kind::Login && r.session.slot == slot && r.session.phase == Phase::Running
        })
        .map(|(id, _)| *id);
    if let Some(id) = existing {
        bring_forward(app, id);
        return Ok(id);
    }

    let exe = app.state::<Arc<AppState>>().cli()?.exe;
    let mut command = CommandBuilder::new(&exe);
    command.args(login_args(slot));
    let id = spawn(app, command, Kind::Login, Session::new(title.clone(), slot))?;
    if let Err(e) = open_window(app, id, &title, "login") {
        logins.dispose(id);
        return Err(format!("Could not open the sign-in window: {e}"));
    }
    Ok(id)
}

/// Start an Antigravity sign-in of account `num` on a pseudo-terminal and open its window. One
/// still running under the same title is brought forward instead.
pub fn start_antigravity(app: &AppHandle, num: u32, title: String) -> Result<u64, String> {
    let logins = app.state::<Logins>();
    let existing = logins
        .runs()
        .iter()
        .find(|(_, r)| {
            r.kind == Kind::AntigravityLogin
                && r.session.title == title
                && r.session.phase == Phase::Running
        })
        .map(|(id, _)| *id);
    if let Some(id) = existing {
        bring_forward(app, id);
        return Ok(id);
    }

    let exe = app.state::<Arc<AppState>>().cli()?.exe;
    let mut command = CommandBuilder::new(&exe);
    command.args(antigravity_login_args(num));
    let session = Session::antigravity_sign_in(title.clone(), num);
    let id = spawn(app, command, Kind::AntigravityLogin, session)?;
    if let Err(e) = open_window(app, id, &title, "login") {
        logins.dispose(id);
        return Err(format!("Could not open the sign-in window: {e}"));
    }
    Ok(id)
}

/// Start `claude setup-token` on a pseudo-terminal for the Add Setup Token dialog, which shows it
/// and reads the token it prints. Its updates arrive as the `setup-token` event; the dialog
/// disposes of it when it closes.
pub fn start_setup_token(app: &AppHandle) -> Result<u64, String> {
    let claude_dir = claude_dir(app)?;
    let argv = setup_token_argv();
    let mut command = CommandBuilder::new(&argv[0]);
    command.args(&argv[1..]);
    let path = claude_dir.and_then(|dir| path_with(&dir, std::env::var_os("PATH").as_deref()));
    if let Some(path) = path {
        command.env("PATH", path);
    }
    spawn(
        app,
        command,
        Kind::SetupToken,
        Session::new("Setup token".into(), None),
    )
}

/// Start `tool`'s installer on a pseudo-terminal and open its install window. An install of the
/// same tool still running is brought forward instead.
pub fn start_install(app: &AppHandle, tool: Tool) -> Result<u64, String> {
    let logins = app.state::<Logins>();
    let existing = logins
        .runs()
        .iter()
        .find(|(_, r)| {
            r.session.install.as_ref() == Some(&tool) && r.session.phase == Phase::Running
        })
        .map(|(id, _)| *id);
    if let Some(id) = existing {
        bring_forward(app, id);
        return Ok(id);
    }

    let exe = app.state::<Arc<AppState>>().cli()?.exe;
    let argv = tool.argv(&exe);
    let mut command = CommandBuilder::new(&argv[0]);
    command.args(&argv[1..]);
    let title = tool.title();
    let id = spawn(app, command, Kind::Install, Session::installing(tool))?;
    if let Err(e) = open_window(app, id, &title, "install") {
        logins.dispose(id);
        return Err(format!("Could not open the install window: {e}"));
    }
    Ok(id)
}

fn bring_forward(app: &AppHandle, id: u64) {
    if let Some(w) = app.get_webview_window(&window_label(id)) {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The folder `claude` is in, as `haryx ai doctor` finds it: on PATH or where Claude Code's
/// installers put it. HaryX's own PATH often lacks that folder, and one added after HaryX started
/// never reaches it. A missing Claude Code is an error naming the fix, rather than cmd's "'claude'
/// is not recognized". `None` when doctor cannot answer (an older haryx): PATH alone, as before.
fn claude_dir(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let report = match app
        .state::<Arc<AppState>>()
        .cli()?
        .json(&["ai", "doctor", "--json"])
    {
        Ok(report) => report,
        Err(_) => return Ok(None),
    };
    claude_from_report(&report).map(|claude| claude.parent().map(Path::to_path_buf))
}

/// `claude` from a `haryx ai doctor --json` report, or its first problem with the fix.
fn claude_from_report(report: &serde_json::Value) -> Result<PathBuf, String> {
    if let Some(claude) = report["claude"].as_str() {
        return Ok(PathBuf::from(claude));
    }
    let problem = &report["problems"][0];
    let message = problem["message"]
        .as_str()
        .unwrap_or("Claude Code is not installed.");
    Err(
        format!("{message} {}", problem["fix"].as_str().unwrap_or(""))
            .trim_end()
            .to_string(),
    )
}

/// `dir` ahead of the folders in `current` (a PATH value).
fn path_with(dir: &Path, current: Option<&OsStr>) -> Option<OsString> {
    let rest = current.map(std::env::split_paths).into_iter().flatten();
    std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(rest)).ok()
}

/// `claude setup-token`. Through `cmd /c` on Windows, which finds `claude.exe` or npm's
/// `claude.cmd` on PATH as a typed command would.
fn setup_token_argv() -> Vec<String> {
    let claude = ["claude", "setup-token"].map(String::from);
    if cfg!(windows) {
        ["cmd.exe", "/c"]
            .map(String::from)
            .into_iter()
            .chain(claude)
            .collect()
    } else {
        claude.to_vec()
    }
}

/// Run `command` on a new pseudo-terminal and track it as `kind`.
fn spawn(
    app: &AppHandle,
    mut command: CommandBuilder,
    kind: Kind,
    session: Session,
) -> Result<u64, String> {
    let logins = app.state::<Logins>();
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: ROWS,
            cols: COLUMNS,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("Could not open a terminal: {e}"))?;
    command.env("TERM", "xterm-256color");
    let program = match kind {
        Kind::Login => "haryx",
        Kind::SetupToken => "claude setup-token",
        Kind::Install => "the installer",
        Kind::AntigravityLogin => "haryx ai --provider antigravity login",
    };
    let mut child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| format!("Could not start {program}: {e}"))?;
    drop(pair.slave); // the child holds its own copy; EOF on the master then means it exited
    let job = child.process_id().map(Job::holding).and_then(|job| {
        job.map_err(|e| log::warn!("{program} will not end with its children: {e}"))
            .ok()
    });
    let io = pair
        .master
        .try_clone_reader()
        .and_then(|r| Ok((r, pair.master.take_writer()?)));
    let (reader, writer) = match io {
        Ok(io) => io,
        Err(e) => {
            let _ = child.kill();
            return Err(format!("Could not read the terminal: {e}"));
        }
    };

    let id = {
        let mut next = logins.next.lock().unwrap_or_else(|e| e.into_inner());
        *next += 1;
        *next
    };
    logins.runs().insert(
        id,
        Run {
            kind,
            session,
            writer,
            killer: child.clone_killer(),
            job,
            master: Some(pair.master),
        },
    );

    let handle = app.clone();
    std::thread::spawn(move || read_output(&handle, id, reader));
    let handle = app.clone();
    std::thread::spawn(move || {
        let status = child.wait().ok();
        let success = status.as_ref().is_some_and(|s| s.success());
        std::thread::sleep(DRAIN);
        let logins = handle.state::<Logins>();
        let (master, installed, signed_in) = logins
            .runs()
            .get_mut(&id)
            .map(|run| {
                run.session
                    .exited_with(success, status.as_ref().map(|s| s.exit_code()));
                let succeeded = run.session.phase == Phase::Succeeded;
                let installed = run
                    .session
                    .install
                    .clone()
                    .filter(|t| succeeded || matches!(t, Tool::Skill(_)));
                let signed_in = succeeded.then(|| run.session.view(id).message).flatten();
                (run.master.take(), installed, signed_in)
            })
            .unwrap_or((None, None, None));
        drop(master); // outside the lock: closing a pseudoconsole waits for its output to drain
        emit(&handle, id);
        match kind {
            Kind::SetupToken => return, // nothing in the store changed
            Kind::Install => {
                if let Some(tool) = installed {
                    if matches!(tool, Tool::Skill(_)) {
                        let _ = handle.emit("skills-finished", ());
                    } else {
                        let _ = handle.emit(INSTALLED_EVENT, tool);
                    }
                }
                return;
            }
            Kind::AntigravityLogin => {
                if let Some(message) = signed_in {
                    let _ = handle.emit(ANTIGRAVITY_SIGNED_IN_EVENT, message);
                }
                return;
            }
            Kind::Login => {}
        }
        handle.state::<Arc<AppState>>().refresh_soon();
        if success {
            // A new or re-signed account: push its metadata, pull what sync holds for it.
            crate::sync::request(&handle, Duration::ZERO);
        }
    });
    Ok(id)
}

fn read_output(app: &AppHandle, id: u64, mut reader: Box<dyn Read + Send>) {
    let mut buffer = [0_u8; 4096];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => return, // EOF/EIO: the terminal closed
            Ok(n) => {
                match app.state::<Logins>().runs().get_mut(&id) {
                    Some(run) => {
                        let queries = run.session.output(&buffer[..n]);
                        if run.session.take_menu_return() {
                            press_return_soon(app, id);
                        }
                        for _ in 0..queries {
                            let answered = run
                                .writer
                                .write_all(CURSOR_REPLY)
                                .and_then(|()| run.writer.flush());
                            if let Err(e) = answered {
                                log::warn!("could not answer the terminal's cursor query: {e}");
                            }
                        }
                    }
                    None => return,
                }
                emit(app, id);
            }
        }
    }
}

/// Press Return in run `id` after [`ENTER_DELAY`], off the caller's thread: after a typed line,
/// and for Antigravity's login menu, which may not be reading keys the moment it is drawn.
fn press_return_soon(app: &AppHandle, id: u64) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(ENTER_DELAY);
        if let Err(e) = handle.state::<Logins>().enter(id) {
            log::warn!("Return was not sent: {e}");
        }
    });
}

fn emit(app: &AppHandle, id: u64) {
    let logins = app.state::<Logins>();
    let Some((kind, view)) = logins.runs().get(&id).map(|r| (r.kind, r.session.view(id))) else {
        return;
    };
    let _ = match kind {
        Kind::Login | Kind::Install | Kind::AntigravityLogin => {
            app.emit_to(window_label(id), "login", view)
        }
        Kind::SetupToken => app.emit(SETUP_TOKEN_EVENT, view),
    };
}

/// Open run `id`'s window, drawing `view` (`login` or `install`, `src/main.ts`).
fn open_window(app: &AppHandle, id: u64, title: &str, view: &str) -> tauri::Result<()> {
    crate::tray::hide_flyout(app);
    let window = WebviewWindowBuilder::new(
        app,
        window_label(id),
        WebviewUrl::App(format!("index.html?view={view}&id={id}").into()),
    )
    .title(title)
    .inner_size(520.0, 520.0)
    .min_inner_size(420.0, 380.0)
    .theme(app.state::<Arc<AppState>>().prefs().theme.window_theme())
    .build()?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        // Closing the window abandons a sign-in still waiting, or cancels an install running.
        if let WindowEvent::Destroyed = event {
            handle.state::<Logins>().dispose(id);
        }
    });
    let _ = window.set_focus();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured from `claude auth login` on a pseudo-terminal (ESC/BEL written out).
    const CLAUDE_LOGIN_OUTPUT: &str = concat!(
        "\u{04}\u{08}\u{08}Opening browser to sign in…\r\n",
        "If the browser didn't open, visit:\r\n",
        "\u{1b}]8;;https://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com\u{07}",
        "\u{1b}[94mhttps://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com\u{1b}[39m\u{1b}]8;;\u{07}\r\n",
        "Paste code here if prompted > ",
    );

    fn transcript(chunks: &[&str]) -> Transcript {
        let mut t = Transcript::default();
        for c in chunks {
            t.append(c.as_bytes());
        }
        t
    }

    #[test]
    fn cleans_claude_login_output_and_finds_link() {
        let t = transcript(&[CLAUDE_LOGIN_OUTPUT]);
        assert_eq!(
            t.text(),
            "Opening browser to sign in…\nIf the browser didn't open, visit:\n\
             https://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com\n\
             Paste code here if prompted > "
        );
        assert_eq!(
            t.url(),
            Some("https://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com")
        );
        assert!(t.awaiting_code());
    }

    #[test]
    fn escape_sequence_split_across_chunks() {
        assert_eq!(transcript(&["a\u{1b}[3", "9mb\r\n"]).text(), "ab\n");
    }

    #[test]
    fn utf8_character_split_across_chunks() {
        let bytes = "sign in…\r\n".as_bytes();
        let mut t = Transcript::default();
        t.append(&bytes[..9]); // inside the three bytes of "…"
        t.append(&bytes[9..]);
        assert_eq!(t.text(), "sign in…\n");
    }

    #[test]
    fn counts_cursor_queries_even_split_across_reads() {
        let mut q = CursorQueries::default();
        assert_eq!(q.count(b"\x1b[?25l\x1b[6n"), 1);
        assert_eq!(q.count(b"\x1b[6"), 0);
        assert_eq!(q.count(b"n hello \x1b"), 1);
        assert_eq!(q.count(b"["), 0);
        assert_eq!(q.count(b"6n\x1b[6n"), 2);
        assert_eq!(
            q.count(b"\x1b[1;1R 6n [6n"),
            0,
            "nothing counted twice or without its ESC"
        );
    }

    #[test]
    fn session_output_reports_the_query_and_hides_it() {
        let mut s = Session::new("t".into(), None);
        assert_eq!(s.output(b"\x1b[6n"), 1);
        assert_eq!(s.output(b"Opening browser\r\n"), 0);
        assert_eq!(s.transcript.text(), "Opening browser\n");
    }

    #[test]
    fn reports_haryx_outcome() {
        let ok = transcript(&["Signed in Account 3: a@x.com [Team]\r\n"]);
        assert_eq!(
            ok.success_message(),
            Some("Signed in Account 3: a@x.com [Team]")
        );
        let merged = transcript(&[
            "Added Account 5: c@x.com [Team]\r\nReplaced the setup token in Account 5; its settings were kept.\r\n",
        ]);
        assert_eq!(
            merged.success_message(),
            Some("Replaced the setup token in Account 5; its settings were kept.")
        );
        let failed = transcript(&[
            "Paste code here if prompted > \r\nError: You signed in as b@x.com, but Account-3 is a@x.com.\r\n",
        ]);
        assert_eq!(
            failed.failure_message(),
            "You signed in as b@x.com, but Account-3 is a@x.com."
        );
        assert!(!failed.awaiting_code());
        assert_eq!(
            transcript(&["\r\n"]).failure_message(),
            "Sign-in did not finish."
        );
    }

    #[test]
    fn detects_overwrite_question() {
        assert!(
            transcript(&["Slot 2 already occupied\r\nOverwrite slot 2? [y/N] "]).awaiting_answer()
        );
    }

    #[test]
    fn strips_conpty_frame_and_keeps_its_text() {
        // ConPTY's first frame (hide cursor, clear, home, window title), then a line drawn with a
        // cursor-forward for a space and a jump to the next row instead of a newline.
        let raw = "\u{1b}[?25l\u{1b}[2J\u{1b}[m\u{1b}[H\u{1b}]0;C:\\haryx.exe\u{07}\u{1b}[?25h\
                   Opening\u{1b}[1Cbrowser\u{1b}[2;1HPaste code here if prompted >\u{1b}[K";
        assert_eq!(clean(raw), "Opening browser\nPaste code here if prompted >");
        assert!(transcript(&[raw]).awaiting_code());
    }

    /// `claude setup-token` as it draws on a pseudo-terminal (captured, URL shortened): words placed
    /// with `CSI n G`, a spinner redrawn one row up, and a full-width input box.
    const SETUP_TOKEN_OUTPUT: &str = concat!(
        "\u{1b}[?2026h\u{1b}[2G\u{1b}[1mThis\u{1b}[7Gwill\u{1b}[12Gguide\u{1b}[18Gyou\u{1b}[22m\r\r\n\r\r\n",
        "\u{1b}[2G\u{1b}[38;2;255;255;255m·\u{1b}[4G\u{1b}[39mOpening\u{1b}[12Gbrowser\r\r\n",
        "\u{1b}[?2026l\u{1b}[?2026h\r\u{1b}[1C\u{1b}[1A\u{1b}[38;2;255;255;255m✢\u{1b}[39m\r\r\n",
        "\r\u{1b}[1C\u{1b}[1ABrowser didn't open?\u{1b}[23GUse the URL\r\r\n\r\r\n",
        "\u{1b}]8;id=1;https://claude.ai/oauth/authorize?x=1\u{07}https://claude.ai/oauth/authorize?x=1\u{1b}]8;;\u{07}\r\r\n\r\r\n",
        "\u{1b}[2GPaste\u{1b}[8Gcode\u{1b}[13Ghere\u{1b}[18Gif\u{1b}[21Gprompted\r\r\n",
        "\u{1b}[2G╭──────╮\r\r\n\u{1b}[2G│\u{1b}[1000G│\r\r\n\u{1b}[2G╰──────╯\r\r\n",
        "\u{1b}[3C\u{1b}[2A\u{1b}[?25h\u{1b}[?2026l",
    );

    #[test]
    fn replays_claude_code_cursor_moves_as_spaces_and_lines() {
        let t = transcript(&[SETUP_TOKEN_OUTPUT]);
        assert_eq!(
            t.text(),
            " This will guide you\n\n Browser didn't open? Use the URL\n\n\
             https://claude.ai/oauth/authorize?x=1\n\n Paste code here if prompted"
        );
        assert_eq!(t.url(), Some("https://claude.ai/oauth/authorize?x=1"));
        assert!(t.awaiting_code());
    }

    #[test]
    fn setup_token_survives_a_screen_clear() {
        let t = transcript(&[
            "\u{1b}[2GYour OAuth token:\r\r\n\u{1b}[38;2;1;2;3msk-ant-oat01-Ab_9-xyzAA\u{1b}[39m\r\r\n",
            "\u{1b}[2J\u{1b}[3J\u{1b}[H",
        ]);
        assert!(!t.text().contains("sk-ant-oat01-"));
        assert_eq!(t.setup_token().as_deref(), Some("sk-ant-oat01-Ab_9-xyzAA"));
        assert_eq!(transcript(&["sk-ant-oat01-"]).setup_token(), None);
        assert_eq!(
            transcript(&["sk-ant-oat02-Next_Gen\r\n"])
                .setup_token()
                .as_deref(),
            Some("sk-ant-oat02-Next_Gen")
        );
        assert_eq!(transcript(&["sk-ant-oatXY-abc"]).setup_token(), None);
    }

    #[test]
    fn cursor_jump_after_the_prompt_keeps_it_the_last_line() {
        let t = transcript(&["Paste code here if prompted > \u{1b}[3;31H"]);
        assert!(t.text().ends_with('\n'));
        assert!(t.awaiting_code());
    }

    #[test]
    fn no_link_without_a_host() {
        assert_eq!(transcript(&["visit https:// "]).url(), None);
        assert_eq!(transcript(&["nothing"]).url(), None);
    }

    #[test]
    fn session_succeeds_with_the_line_haryx_printed_even_after_exit() {
        let mut s = Session::new("Sign In Again: a@x.com".into(), Some(3));
        s.output(CLAUDE_LOGIN_OUTPUT.as_bytes());
        let running = s.view(7);
        assert_eq!(running.state, "running");
        assert!(running.awaiting_code);
        assert_eq!(running.message, None);
        s.exited(true);
        assert_eq!(s.view(7).message.as_deref(), Some("Nothing was changed."));
        s.output(b"\r\nSigned in Account 3: a@x.com\r\n"); // drained late
        let done = s.view(7);
        assert_eq!(done.state, "succeeded");
        assert_eq!(
            done.message.as_deref(),
            Some("Signed in Account 3: a@x.com")
        );
        assert!(!done.awaiting_code, "a finished run waits for nothing");
    }

    #[test]
    fn session_fails_with_the_error_line() {
        let mut s = Session::new("Sign In New Account".into(), None);
        s.output(b"Error: Sign-in did not finish (Claude Code exited with an error).\r\n");
        s.exited(false);
        let v = s.view(1);
        assert_eq!(v.state, "failed");
        assert_eq!(
            v.message.as_deref(),
            Some("Sign-in did not finish (Claude Code exited with an error).")
        );
    }

    #[test]
    fn cancel_wins_over_the_exit_it_causes_and_stops_input() {
        let mut s = Session::new("t".into(), None);
        assert_eq!(s.input_line("abc#def\n").as_deref(), Some("abc#def"));
        assert_eq!(s.input_line("  \r\n"), None);
        assert_eq!(s.enter_key(), Some("\r"));
        assert!(s.cancel());
        assert!(!s.cancel(), "only the first cancel kills");
        s.exited(false);
        assert_eq!(s.view(1).state, "cancelled");
        assert_eq!(s.input_line("abc"), None);
        assert_eq!(s.enter_key(), None);
    }

    #[test]
    fn install_runs_report_the_installers_outcome_without_sign_in_parts() {
        let mut s = Session::installing(Tool::Gemini);
        s.output(b"Open https://example.com to sign in\r\nInstalling @google/gemini-cli\r\n");
        let v = s.view(7);
        assert_eq!(v.title, "Install Gemini CLI");
        assert_eq!(
            (v.state, v.message, v.install),
            ("running", None, Some(Tool::Gemini))
        );
        assert!(v.text.contains("Installing @google/gemini-cli"));
        assert_eq!(
            (v.url, v.awaiting_code, v.awaiting_answer),
            (None, false, false)
        );
        assert_eq!(
            s.input_line("y").as_deref(),
            Some("y"),
            "answers go in while running"
        );

        s.exited_with(true, Some(0));
        let v = s.view(7);
        assert_eq!(v.state, "succeeded");
        assert_eq!(v.message.as_deref(), Some("Gemini CLI is installed."));

        let mut s = Session::installing(Tool::Claude);
        s.output(b"Error: something went wrong\r\n");
        s.exited_with(false, Some(3));
        let v = s.view(1);
        assert_eq!(v.state, "failed");
        assert_eq!(
            v.message.as_deref(),
            Some("The installer stopped (exit code 3). Its output below says why.")
        );

        let mut s = Session::installing(Tool::Antigravity);
        assert!(s.cancel());
        s.exited_with(false, Some(1));
        let v = s.view(1);
        assert_eq!(v.state, "cancelled");
        assert_eq!(v.message.as_deref(), Some(install::CANCELLED_MESSAGE));
    }

    /// Antigravity CLI's first screens when signed out (captured on macOS, URL shortened).
    const AGY_MENU: &str = "You are currently not signed in.\r\nSelect login method:\r\n> 1. Google OAuth\r\n  2. Use a Google Cloud project\r\n";
    const AGY_LINK: &str = "Your browser should open automatically. If not: Copy and paste the URL\r\nhttps://accounts.google.com/o/oauth2/auth?client_id=x\r\nIf you aren't automatically redirected, paste the authorization code below:\r\n";

    #[test]
    fn antigravity_login_runs_haryx_until_signed_in() {
        assert_eq!(
            antigravity_login_args(4),
            [
                "ai",
                "--provider",
                "antigravity",
                "login",
                "4",
                "--until-signed-in"
            ]
        );
    }

    #[test]
    fn antigravity_menu_gets_one_return_and_only_for_antigravity() {
        let mut s = Session::antigravity_sign_in("Sign In to Antigravity (work)".into(), 2);
        s.output(b"You are currently not signed in.\r\n");
        assert!(!s.take_menu_return(), "not before the menu");
        s.output(AGY_MENU.as_bytes());
        assert!(s.take_menu_return());
        assert!(!s.take_menu_return(), "only once");
        s.output(AGY_MENU.as_bytes());
        assert!(!s.take_menu_return(), "not for a repaint");

        let mut claude = Session::new("Sign in new account".into(), None);
        claude.output(AGY_MENU.as_bytes());
        assert!(!claude.take_menu_return());
    }

    #[test]
    fn antigravity_sign_in_shows_the_link_code_field_and_outcome() {
        let mut s = Session::antigravity_sign_in("t".into(), 2);
        s.output(AGY_MENU.as_bytes());
        s.output(AGY_LINK.as_bytes());
        let v = s.view(1);
        assert!(v.antigravity);
        assert_eq!(
            v.url.as_deref(),
            Some("https://accounts.google.com/o/oauth2/auth?client_id=x")
        );
        assert!(v.awaiting_code);

        s.output(b"Signed in Antigravity account work as a@x.com.\r\n");
        s.exited_with(true, Some(0));
        let v = s.view(1);
        assert_eq!(v.state, "succeeded");
        assert_eq!(
            v.message.as_deref(),
            Some("Signed in Antigravity account work as a@x.com.")
        );

        let mut s = Session::antigravity_sign_in("t".into(), 2);
        s.output(b"Error: Antigravity CLI ended before the sign-in was saved.\r\n");
        s.exited_with(false, Some(1));
        assert_eq!(
            s.view(1).message.as_deref(),
            Some("Antigravity CLI ended before the sign-in was saved.")
        );

        let mut s = Session::antigravity_sign_in("t".into(), 2);
        s.cancel();
        s.exited_with(false, None);
        assert_eq!(
            s.view(1).message.as_deref(),
            Some("Sign-in cancelled. Nothing was changed.")
        );
    }

    #[test]
    fn sign_in_views_are_not_install_views() {
        assert_eq!(Session::new("t".into(), None).view(1).install, None);
    }

    #[test]
    fn transcript_is_bounded() {
        let mut t = Transcript::default();
        for _ in 0..100 {
            t.append(&[b'x'; 4096]);
        }
        assert!(t.raw.len() <= MAX_RAW);
    }

    #[test]
    fn setup_token_finds_claude_where_doctor_did() {
        let report = serde_json::json!({"claude": "/h/.local/bin/claude", "problems": []});
        assert_eq!(
            claude_from_report(&report),
            Ok(PathBuf::from("/h/.local/bin/claude"))
        );
        let dir = Path::new("/h/.local/bin");
        let joined = path_with(
            dir,
            Some(OsStr::new(
                &std::env::join_paths(["/usr/bin", "/bin"]).unwrap(),
            )),
        )
        .unwrap();
        let parts: Vec<PathBuf> = std::env::split_paths(&joined).collect();
        assert_eq!(
            parts,
            ["/h/.local/bin", "/usr/bin", "/bin"].map(PathBuf::from)
        );
        assert_eq!(
            std::env::split_paths(&path_with(dir, None).unwrap()).collect::<Vec<_>>(),
            [PathBuf::from("/h/.local/bin")]
        );
    }

    #[test]
    fn setup_token_without_claude_names_the_fix() {
        let report = serde_json::json!({"claude": null, "problems": [
            {"code": "claude_missing", "message": "Claude Code is not installed, or haryx cannot find it.",
             "fix": "Install it with `irm https://claude.ai/install.ps1 | iex`."}]});
        let error = claude_from_report(&report).unwrap_err();
        assert!(error.starts_with("Claude Code is not installed"));
        assert!(error.contains("install.ps1"));
    }

    #[test]
    fn setup_token_runs_claude_through_cmd_on_windows() {
        let argv = setup_token_argv();
        let tail = &argv[argv.len() - 2..];
        assert_eq!(tail, ["claude", "setup-token"]);
        assert_eq!(argv.len() == 4, cfg!(windows));
    }

    #[test]
    fn login_arguments() {
        assert_eq!(login_args(Some(4)), ["ai", "login", "4"]);
        assert_eq!(login_args(None), ["ai", "login"]);
    }
}
