//! GitHub Copilot CLI (`copilot`): the `copilot-cli` keychain item, `$COPILOT_HOME/config.json`
//! (default `~/.copilot`) for `loggedInUsers`, and for the token itself only without a keychain.
//!
//! - **Switching.** HaryX writes the keychain item and `config.json`'s sign-in keys itself.
//!   `copilot login --with-token` is not used: its help and the docs do not say it makes that
//!   account the one Copilot uses, and Copilot remembers the last-used account under a key the
//!   docs do not name. The sign-in keys of `config.json` (see [`signin`]) travel with each saved
//!   account, so after a switch Copilot's own last-used user is the account switched to.
//! - **Several signed-in accounts.** Copilot can keep several (`/user`), one keychain item each.
//!   HaryX keeps one live sign-in per tool, and the shared keychain store replaces every
//!   `copilot-cli` item with the one it writes, so a switch would drop the other accounts. HaryX
//!   refuses instead: with more than one account in `loggedInUsers`, `add` and `switch` stop and
//!   ask the user to sign the others out in Copilot first. Accounts added through HaryX never
//!   reach that state: `add` clears the live sign-in before `copilot login`.
//! - **Account name.** The item is found by service alone; its account name (`host:login`) is
//!   kept as found and written back as recorded with each account, never guessed.
//! - **Identity.** The login from that account name when it reads as `host:login`, otherwise from
//!   `GET https://api.github.com/user` (github.com accounts only). Tokens (`gho_`) never expire
//!   and are never refreshed. A token GitHub refuses or rate-limits (403, 429) is not sent again
//!   until the next run.
//! - **GitHub Enterprise.** A token for another host is never sent to api.github.com: the
//!   identity comes from the account name alone, and usage is not read.
//! - **Environment.** `COPILOT_GITHUB_TOKEN`, `GH_TOKEN` and `GITHUB_TOKEN` win over the saved
//!   sign-in, so a switch has no effect while one is set: [`Tool::warnings`] says so.
//! - **Per OS.** macOS: generic password, service `copilot-cli` (docs). Linux: Secret Service
//!   item with `service = copilot-cli` (keytar's schema; not yet seen on a real machine).
//!   Windows: Credential Manager names the credential by service *and* account, which HaryX
//!   cannot find without the account, so only the plaintext `config.json` is switched there.

mod github;
mod signin;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::live::LiveStore;
use super::live::file::LiveFile;
use super::live::keychain::{self, Item, LiveKeychain};
use super::tool::{Credential, Identity, Secret, SignIn, Tool, Usage};
use crate::error::{Error, Result};
use crate::paths::PathEnv;
use crate::provider::Provider;
pub use github::{GitHubApi, SystemGitHub};
use signin::{Config, SignIn as Saved};

/// The keychain service Copilot files its token under.
const SERVICE: &str = "copilot-cli";
/// The variables Copilot reads a token from before its saved sign-in, in its order.
pub const TOKEN_VARS: [&str; 3] = ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"];

/// The adapter, built from the process environment.
pub fn tool(env: &PathEnv) -> Result<Box<dyn Tool>> {
    let home = std::env::var_os("COPILOT_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| env.home.join(".copilot"), PathBuf::from);
    let keychain = live_item().map(|item| LiveKeychain::new(keychain::system(), item, "copilot"));
    let token_var = env_token_var(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()));
    Ok(Box::new(Copilot::new(
        home,
        keychain,
        Arc::new(SystemGitHub),
        token_var,
    )))
}

/// The first token variable that is set, as Copilot would pick it.
pub fn env_token_var(is_set: impl Fn(&str) -> bool) -> Option<&'static str> {
    TOKEN_VARS.into_iter().find(|name| is_set(name))
}

/// Copilot's keychain item on this OS, `None` where HaryX cannot find it (Windows).
fn live_item() -> Option<Item> {
    if cfg!(target_os = "macos") {
        Some(Item::MacGeneric {
            service: SERVICE.into(),
        })
    } else if cfg!(windows) {
        None
    } else {
        Some(Item::SecretService {
            label: SERVICE.into(),
            attributes: vec![("service".into(), SERVICE.into())],
            account_attribute: "account".into(),
        })
    }
}

pub struct Copilot {
    keychain: Option<LiveKeychain>,
    config: LiveFile,
    api: Arc<dyn GitHubApi>,
    token_var: Option<&'static str>,
    /// Logins read from GitHub this run, by token, so a sign-in wait polls GitHub once.
    logins: Mutex<HashMap<String, String>>,
    /// Tokens GitHub refused or rate-limited this run: not sent again until the next run.
    limited: Mutex<HashSet<String>>,
}

impl Copilot {
    pub fn new(
        home: PathBuf,
        keychain: Option<LiveKeychain>,
        api: Arc<dyn GitHubApi>,
        token_var: Option<&'static str>,
    ) -> Self {
        Copilot {
            keychain,
            config: LiveFile::new(home.join("config.json")),
            api,
            token_var,
            logins: Mutex::new(HashMap::new()),
            limited: Mutex::new(HashSet::new()),
        }
    }

    /// One GitHub call with `token`, unless GitHub refused or limited it earlier this run.
    fn call<T>(&self, token: &str, f: impl FnOnce(&dyn GitHubApi) -> Result<T>) -> Result<T> {
        if self.limited.lock().is_ok_and(|l| l.contains(token)) {
            return Err(github::http_error(429));
        }
        let out = f(self.api.as_ref());
        if let Err(e) = &out
            && github::is_limited(e)
            && let Ok(mut l) = self.limited.lock()
        {
            l.insert(token.to_owned());
        }
        out
    }

    fn read_config(&self) -> Result<Config> {
        signin::parse_config(self.config.read()?.as_deref())
    }

    /// Write `config` with `keys` as its sign-in keys, when that changes anything.
    fn write_config(&self, config: &Config, keys: &Config) -> Result<()> {
        let next = signin::with_sign_in(config, keys);
        if &next == config {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(&Value::Object(next))?;
        self.config.write(&format!("{text}\n"))
    }

    /// Remove the keychain item. Where there is no keychain to reach, a plaintext sign-in is the
    /// only kind there can be, so that failure is only logged.
    fn clear_keychain(&self, plaintext: bool) -> Result<()> {
        let Some(k) = &self.keychain else {
            return Ok(());
        };
        match k.clear() {
            Err(e) if plaintext => {
                log::debug!("copilot: keychain not cleared ({e}); the sign-in is plaintext");
                Ok(())
            }
            other => other,
        }
    }

    fn login(&self, account: Option<&str>, token: &str) -> Result<(String, String)> {
        if let Some(found) = account.and_then(host_login) {
            return Ok(found);
        }
        if let Some(host) = account.and_then(account_host)
            && !github::is_github_com(&host)
        {
            return Err(Error::Credential(format!(
                "HaryX cannot tell which GitHub Enterprise account ({host}) this is"
            )));
        }
        let known = self.logins.lock().ok().and_then(|m| m.get(token).cloned());
        let login = match known {
            Some(l) => l,
            None => {
                let l = self.call(token, |api| github::login(api, token))?;
                if let Ok(mut m) = self.logins.lock() {
                    m.insert(token.to_owned(), l.clone());
                }
                l
            }
        };
        Ok(("github.com".into(), login))
    }
}

/// The host of a keychain account name `https://ghe.example.com:octocat`, when it names one.
fn account_host(account: &str) -> Option<String> {
    let (host, _) = account.rsplit_once(':')?;
    let host = host
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    (host.contains('.') && !host.contains(['/', ' ', '@'])).then(|| host.to_owned())
}

/// `(host, login)` from a keychain account name `https://github.com:octocat`.
fn host_login(account: &str) -> Option<(String, String)> {
    let (host, login) = account.rsplit_once(':')?;
    let host = host
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    (!host.is_empty() && github::is_login(login)).then(|| (host.to_owned(), login.to_owned()))
}

fn several_accounts(count: usize) -> Error {
    Error::Switch(format!(
        "GitHub Copilot has {count} accounts signed in, and HaryX switches one at a time. \
         In copilot, sign out of all but one with /user or /logout, then try again."
    ))
}

impl Tool for Copilot {
    fn provider(&self) -> Provider {
        Provider::Copilot
    }

    fn read_live(&self) -> Result<Option<Secret>> {
        let config = self.read_config()?;
        let count = signin::logged_in_count(&config);
        if count > 1 {
            return Err(several_accounts(count));
        }
        let keys = signin::sign_in_keys(&config);
        let plaintext = signin::has_token(&keys);
        let entry = match self.keychain.as_ref().map(LiveKeychain::entry).transpose() {
            Ok(found) => found.flatten(),
            Err(e) if plaintext => {
                log::debug!("copilot: keychain not read ({e}); using the plaintext sign-in");
                None
            }
            Err(e) => return Err(e),
        };
        let sign_in = Saved {
            keychain: entry,
            config: keys,
        };
        Ok(sign_in
            .token()
            .is_some()
            .then(|| Secret::new(sign_in.to_text())))
    }

    /// `config.json` first, then the keychain item; a failed keychain write puts `config.json`
    /// back, so a failure never leaves one account's users with another's token.
    fn write_live(&self, secret: &Secret) -> Result<()> {
        let sign_in = Saved::parse(secret.expose())?;
        if sign_in.keychain.is_some() && self.keychain.is_none() {
            return Err(Error::CredentialWrite(
                "this GitHub Copilot sign-in lives in a keychain HaryX cannot write here".into(),
            ));
        }
        let before = self.config.read()?;
        let config = signin::parse_config(before.as_deref())?;
        self.write_config(&config, &sign_in.config)?;
        let keychain = match (&sign_in.keychain, &self.keychain) {
            (Some(entry), Some(k)) => k.write(&entry.to_text()),
            _ => self.clear_keychain(true),
        };
        if let Err(e) = keychain {
            let put_back = match &before {
                Some(text) => self.config.write(text),
                None => self.config.clear(),
            };
            if let Err(back) = put_back {
                log::warn!(
                    "copilot: config.json not put back after a failed keychain write: {back}"
                );
            }
            return Err(e);
        }
        Ok(())
    }

    fn clear_live(&self) -> Result<()> {
        let config = self.read_config()?;
        let plaintext = signin::has_token(&signin::sign_in_keys(&config));
        self.clear_keychain(plaintext)?;
        self.write_config(&config, &Config::new())
    }

    fn forget_previous(&self) -> Result<()> {
        if let Some(Err(e)) = self.keychain.as_ref().map(LiveKeychain::forget_previous) {
            log::debug!("copilot: previous keychain sign-in not removed: {e}");
        }
        self.config.forget_previous()
    }

    fn identity(&self, secret: &Secret) -> Result<Identity> {
        let sign_in = Saved::parse(secret.expose())?;
        let (account, token) = sign_in
            .token()
            .ok_or_else(|| Error::Validation("not a GitHub Copilot sign-in HaryX saved".into()))?;
        let (host, login) = self.login(account, token)?;
        Ok(Identity {
            key: format!("{host}:{login}").to_ascii_lowercase(),
            email: Some(login),
            plan: None,
            credential: Credential::Oauth,
            key_hint: None,
        })
    }

    fn cli_processes(&self) -> &'static [&'static str] {
        &["copilot"]
    }

    fn follows(&self) -> &'static [&'static str] {
        &["cli"]
    }

    fn sign_in(&self) -> SignIn {
        SignIn::Command(vec!["copilot".into(), "login".into()])
    }

    fn usage(&self, secret: &Secret) -> Result<Option<Usage>> {
        let sign_in = Saved::parse(secret.expose())?;
        let (account, token) = sign_in
            .token()
            .ok_or_else(|| Error::Validation("not a GitHub Copilot sign-in HaryX saved".into()))?;
        if let Some(host) = account.and_then(account_host)
            && !github::is_github_com(&host)
        {
            return Err(Error::General(format!(
                "HaryX does not read GitHub Enterprise usage ({host})"
            )));
        }
        self.call(token, |api| github::usage(api, token, now()))
            .map(Some)
    }

    fn warnings(&self) -> Vec<String> {
        self.token_var
            .map(|var| {
                format!(
                    "{var} is set, so GitHub Copilot uses that token and not the account HaryX \
                     switches to. Unset it to use the saved sign-in."
                )
            })
            .into_iter()
            .collect()
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
