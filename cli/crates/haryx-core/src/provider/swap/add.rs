//! Adding an account (`add`) and signing a slot in again (`login <num>`).
//!
//! HaryX parks the current sign-in in its slot (capture back), clears the live one, and lets the
//! tool sign in as it always does (`grok login`, or the app's own sign-in). The new sign-in is
//! saved in a slot and stays live. Cancelled, failed or timed out (10 minutes), the parked
//! sign-in is put back exactly. HaryX never runs a tool's sign-out: it may revoke the token a
//! parked slot still holds.

use std::time::{Duration, Instant};

use super::store::{Account, Saved};
use super::switch::{self, Capture, Swap};
use super::tool::{Secret, SignIn};
use crate::error::{Error, Result};

/// How often the live store is checked during an app sign-in.
const POLL: Duration = Duration::from_secs(2);

/// How a sign-in ended.
#[derive(Clone, Debug, PartialEq)]
pub enum SignInEnd {
    SignedIn(Secret),
    Cancelled,
    TimedOut,
}

/// Runs a tool's sign-in and waits for it. `poll` answers the new live sign-in, if any yet.
pub trait SignInRunner {
    fn run(
        &self,
        how: &SignIn,
        timeout: Duration,
        poll: &dyn Fn() -> Result<Option<Secret>>,
    ) -> Result<SignInEnd>;
}

/// What [`add`] did.
#[derive(Debug)]
pub enum Added {
    Saved {
        account: Box<Account>,
        saved: Saved,
        capture: Capture,
    },
    /// The sign-in was cancelled or timed out; the parked sign-in is live again.
    Cancelled { timed_out: bool },
}

/// Options of [`add`]: an alias for the new slot, `login <num>` (the sign-in must be that slot's
/// account), `--reopen`, and the clock.
#[derive(Clone, Debug, Default)]
pub struct AddOptions {
    pub alias: Option<String>,
    pub into: Option<i64>,
    pub reopen: bool,
    pub now: i64,
}

/// Save a pasted API key as a slot (`add-key`, Grok). The live sign-in is left alone: switch to
/// the new slot to use it.
pub fn add_key(
    swap: Swap<'_>,
    key: &str,
    alias: Option<&str>,
    now: i64,
) -> Result<(Account, Saved)> {
    let secret = swap.tool.api_key(key)?.ok_or_else(|| {
        Error::Validation(format!(
            "{} accounts sign in; they take no API keys",
            swap.tool.provider().label()
        ))
    })?;
    let identity = swap.tool.identity(&secret)?;
    swap.store.save(&secret, &identity, alias, None, now)
}

/// Sign in another account (or slot `opts.into` again) through the tool's own sign-in.
pub fn add(swap: Swap<'_>, runner: &dyn SignInRunner, opts: &AddOptions) -> Result<Added> {
    if let Some(num) = opts.into {
        swap.store.find(&num.to_string())?;
    }
    let _lock = swap.store.switch_lock()?;
    // The app sign-in opens the app itself; for a command sign-in a running app would keep the
    // old account in memory.
    switch::close_app(swap, opts.reopen)?;
    swap.tool.before_capture();
    let parked = swap.tool.read_live()?;
    let capture = switch::capture(swap, parked.as_ref(), opts.now)?;
    swap.tool.clear_live()?;
    let ended = wait_for_sign_in(swap, runner, parked.as_ref());
    let secret = match ended {
        Ok(SignInEnd::SignedIn(secret)) => secret,
        Ok(SignInEnd::Cancelled) => return put_back(swap, parked.as_ref(), false),
        Ok(SignInEnd::TimedOut) => return put_back(swap, parked.as_ref(), true),
        Err(e) => return Err(switch::undo(swap.tool, parked.as_ref(), e)),
    };
    match keep(swap, &secret, opts) {
        Ok((account, saved)) => Ok(Added::Saved {
            account: Box::new(account),
            saved,
            capture,
        }),
        Err(e) => Err(switch::undo(swap.tool, parked.as_ref(), e)),
    }
}

fn wait_for_sign_in(
    swap: Swap<'_>,
    runner: &dyn SignInRunner,
    parked: Option<&Secret>,
) -> Result<SignInEnd> {
    let poll = || new_sign_in(swap, parked);
    let ended = runner.run(&swap.tool.sign_in(), swap.tool.sign_in_timeout(), &poll)?;
    // A sign-in that landed as the runner gave up still counts.
    match ended {
        SignInEnd::SignedIn(_) => Ok(ended),
        other => Ok(poll()?.map_or(other, SignInEnd::SignedIn)),
    }
}

/// The live sign-in, once there is one the tool can read that is not the parked one.
fn new_sign_in(swap: Swap<'_>, parked: Option<&Secret>) -> Result<Option<Secret>> {
    Ok(swap
        .tool
        .read_live()?
        .filter(|s| Some(s) != parked && swap.tool.identity(s).is_ok()))
}

/// Save the new sign-in in its slot and make it the active one.
fn keep(swap: Swap<'_>, secret: &Secret, opts: &AddOptions) -> Result<(Account, Saved)> {
    let identity = swap.tool.identity(secret)?;
    let (account, saved) = swap.store.save(
        secret,
        &identity,
        opts.alias.as_deref(),
        opts.into,
        opts.now,
    )?;
    swap.store.set_active(Some(account.num))?;
    swap.store.log_switch(opts.now, account.num)?;
    swap.tool.forget_previous()?;
    Ok((account, saved))
}

fn put_back(swap: Swap<'_>, parked: Option<&Secret>, timed_out: bool) -> Result<Added> {
    if let Err(e) = switch::restore(swap.tool, parked) {
        let label = swap.tool.provider().label();
        let cancelled = Error::Switch(format!("The {label} sign-in did not finish"));
        return Err(switch::mixed(swap.tool, &cancelled, &e));
    }
    swap.tool.forget_previous()?;
    Ok(Added::Cancelled { timed_out })
}

/// The real sign-in: run the tool's command in this terminal, or open its app and wait.
pub struct SystemSignIn<'a> {
    pub apps: &'a dyn super::app::AppControl,
    pub app: Option<super::tool::AppInfo>,
}

impl SignInRunner for SystemSignIn<'_> {
    fn run(
        &self,
        how: &SignIn,
        timeout: Duration,
        poll: &dyn Fn() -> Result<Option<Secret>>,
    ) -> Result<SignInEnd> {
        match how {
            SignIn::Command(argv) => run_command(argv, timeout),
            SignIn::OpenApp => {
                let app = self.app.as_ref().ok_or_else(|| {
                    Error::Validation("this tool has no app to sign in with".into())
                })?;
                self.apps.open(app)?;
                wait(timeout, poll, || false)
            }
        }
    }
}

/// Poll until a sign-in lands, `done` says the sign-in is over, or the time runs out.
fn wait(
    timeout: Duration,
    poll: &dyn Fn() -> Result<Option<Secret>>,
    mut done: impl FnMut() -> bool,
) -> Result<SignInEnd> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(secret) = poll()? {
            return Ok(SignInEnd::SignedIn(secret));
        }
        if done() {
            return Ok(SignInEnd::Cancelled);
        }
        if Instant::now() >= deadline {
            return Ok(SignInEnd::TimedOut);
        }
        std::thread::sleep(POLL);
    }
}

/// Run the sign-in command with this terminal until it exits; [`add`] then reads what it wrote.
/// Ctrl-C reaches the command, not HaryX, so HaryX is still there to put the parked sign-in back.
fn run_command(argv: &[String], timeout: Duration) -> Result<SignInEnd> {
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| Error::Validation("empty sign-in command".into()))?;
    let _ignore = interrupts::Ignored::new();
    let mut child = std::process::Command::new(program)
        .args(args)
        .spawn()
        .map_err(|e| Error::Validation(format!("could not run {program}: {e}")))?;
    let exited = std::cell::Cell::new(false);
    let ended = wait(timeout, &|| Ok(None), || {
        let gone = matches!(child.try_wait(), Ok(Some(_)) | Err(_));
        exited.set(gone);
        gone
    });
    if !exited.get() {
        let _ = child.kill();
        let _ = child.wait();
    }
    ended
}

mod interrupts {
    /// Ctrl-C is ignored by HaryX while held (it still reaches the child), as `system(3)` does.
    pub struct Ignored {
        #[cfg(unix)]
        old: libc::sighandler_t,
    }

    impl Ignored {
        pub fn new() -> Self {
            // SAFETY: ignoring Ctrl-C has no preconditions; the old state is put back on drop.
            #[cfg(windows)]
            unsafe {
                windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 1);
            }
            Ignored {
                // SAFETY: installing SIG_IGN has no preconditions; the old handler is put back on drop.
                #[cfg(unix)]
                old: unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) },
            }
        }
    }

    impl Drop for Ignored {
        fn drop(&mut self) {
            // SAFETY: puts back the handler `new` replaced.
            #[cfg(unix)]
            unsafe {
                libc::signal(libc::SIGINT, self.old);
            }
            // SAFETY: undoes `new`'s call.
            #[cfg(windows)]
            unsafe {
                windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests;
