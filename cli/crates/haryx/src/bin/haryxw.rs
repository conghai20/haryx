//! `haryxw`: haryx without a console window, for the Windows background tasks (a console program
//! started by Task Scheduler would flash a window at every run). Same commands as `haryx`; leading
//! `--env NAME=VALUE` pairs set the store variables the task cannot carry. Output goes nowhere unless
//! redirected, so the wake tick logs to its file as usual.
//!
//! It runs the `haryx.exe` beside it with a hidden console rather than doing the work itself: this
//! process has no console, so Windows would open a visible one for every console program it started
//! (`git`, `claude`, `gh`, ...). Programs started below `haryx.exe` share its hidden console.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    let (env, argv) = match haryx::entry::split_env_args(&haryx::entry::args()) {
        Ok(split) => split,
        Err(message) => {
            eprintln!("haryxw: {message}");
            return ExitCode::from(2);
        }
    };
    for (name, value) in env {
        // SAFETY: at startup, before any other thread exists; only haryx's own store variables.
        unsafe { std::env::set_var(name, value) };
    }
    #[cfg(windows)]
    if let Some(code) = run_hidden(&argv) {
        return code;
    }
    haryx::entry::run(&argv)
}

/// Run `haryx.exe argv` with a hidden console and wait for it. `None` when it could not be started,
/// so the caller still does the work itself.
#[cfg(windows)]
fn run_hidden(argv: &[String]) -> Option<ExitCode> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let console = std::env::current_exe().ok()?.with_file_name("haryx.exe");
    let mut child = std::process::Command::new(console)
        .args(argv)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    // Started: never fall back from here, or the command would run twice.
    let code = child.wait().ok().and_then(|status| status.code());
    Some(ExitCode::from(
        code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1),
    ))
}
