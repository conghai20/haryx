//! What a tool adapter provides to the shared swap flow ([`super::switch`], [`super::add`]).

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::provider::Provider;

/// A tool's sign-in as HaryX moves it: opaque text only the adapter understands (one JSON entry, a
/// token). Never printed, logged or put in JSON: `Debug` hides it, and there is no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Self {
        Secret(text.into())
    }

    /// The text, for the adapter and the sealed store only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The last four characters, for an API key's `keyHint`.
    pub fn hint(&self) -> String {
        let chars: Vec<char> = self.0.trim().chars().collect();
        chars[chars.len().saturating_sub(4)..].iter().collect()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// How a slot signs in: the `credential` field of the contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Credential {
    #[default]
    Oauth,
    ApiKey,
}

/// Who a sign-in belongs to, read from the sign-in alone (no network).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// Stable across sign-ins of the same account (user id, account id); never a token.
    pub key: String,
    /// Shown name: the email, GitHub login (Copilot) or numeric user id (Zed).
    pub email: Option<String>,
    pub plan: Option<String>,
    pub credential: Credential,
    /// Last four characters, API keys only.
    pub key_hint: Option<String>,
}

/// An editor app that reads its sign-in at start, so a switch needs it closed (`appRunning`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    /// The name in messages and in the `appRunning` error (`Zed`).
    pub name: &'static str,
    /// Process names (basename, without `.exe`, compared ignoring case).
    pub processes: &'static [&'static str],
    /// macOS bundle id, for a polite quit and `open -b`.
    pub mac_bundle: Option<&'static str>,
    /// The command that starts the app again after a `--reopen` switch (Windows, Linux).
    pub launch: &'static [&'static str],
}

/// How a tool signs a new account in ([`super::add`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignIn {
    /// Run this in the terminal (`grok login`); its exit ends the wait.
    Command(Vec<String>),
    /// Open the app and wait for the user to sign in there.
    OpenApp,
}

/// One usage window. [`super::usage::usage_json`] renders it in the contract's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    /// `day`, `week`, `month` or `period`.
    pub kind: &'static str,
    /// Percent used, 0 to 100.
    pub utilization: f64,
    /// When the window resets, unix seconds.
    pub resets_at: Option<i64>,
    /// The window's length in seconds (a month's real length), for the pace forecast.
    pub period_s: Option<i64>,
}

/// A usage reading: the tool's plan name and its windows, read at `read_at` (unix seconds).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub read_at: i64,
}

/// One tool, as the swap flow sees it. Adapters live in `swap/<id>.rs` and are registered in
/// [`super::tool_for`].
pub trait Tool: Send + Sync {
    fn provider(&self) -> Provider;

    /// The live sign-in the tool uses now, `None` when signed out.
    fn read_live(&self) -> Result<Option<Secret>>;
    /// Install a sign-in as the live one, keeping the previous value beside it.
    fn write_live(&self, secret: &Secret) -> Result<()>;
    /// Remove the live sign-in (never the tool's own sign-out, which may revoke the token).
    fn clear_live(&self) -> Result<()>;
    /// Drop the previous value kept by [`Tool::write_live`], once the tool runs on the new one.
    fn forget_previous(&self) -> Result<()> {
        Ok(())
    }
    /// Just before a switch or an add captures the live sign-in back: under the switch lock, with
    /// the tool's app closed. A tool whose expired live sign-in cannot say whose it is (Kiro's
    /// opaque tokens) refreshes it here, and never on a plain read.
    fn before_capture(&self) {}

    /// Who a sign-in belongs to. Errors when the text is not one this tool can keep.
    fn identity(&self, secret: &Secret) -> Result<Identity>;

    /// The editor app that must be closed for a switch, `None` for CLI tools.
    fn app(&self) -> Option<AppInfo> {
        None
    }
    /// CLI process names whose running sessions keep their account until restarted.
    fn cli_processes(&self) -> &'static [&'static str] {
        &[]
    }
    /// Which surfaces follow the live sign-in (the contract's `follows`).
    fn follows(&self) -> &'static [&'static str];

    /// How to sign in a new account.
    fn sign_in(&self) -> SignIn;
    /// How long [`super::add`] waits for a sign-in before putting the parked one back.
    fn sign_in_timeout(&self) -> Duration {
        Duration::from_secs(600)
    }

    /// The live sign-in for a pasted API key (`add-key`), `None` when the tool takes no keys.
    fn api_key(&self, _key: &str) -> Result<Option<Secret>> {
        Ok(None)
    }

    /// A usage reading, `None` when the tool has none (Zed).
    fn usage(&self, _secret: &Secret) -> Result<Option<Usage>> {
        Ok(None)
    }
    /// Why a switch may not take effect right now, in words for `list` and `doctor` (Copilot:
    /// a token in the environment wins over the saved sign-in). Never carries a token.
    fn warnings(&self) -> Vec<String> {
        Vec::new()
    }
    /// Whether a sign-in is near expiry and can be refreshed (a parked one, before use).
    fn needs_refresh(&self, _secret: &Secret, _now: i64) -> bool {
        false
    }
    /// The refreshed sign-in. Only [`super::refresh::fresh_sign_in`] calls this, under the
    /// switch lock and the refresh lease, and seals the answer before anything uses it.
    fn refresh(
        &self,
        _secret: &Secret,
        _now: i64,
    ) -> std::result::Result<Secret, super::refresh::RefreshError> {
        Err(super::refresh::RefreshError::Transient(
            "this tool's sign-ins are not refreshed".into(),
        ))
    }
    /// Whether this sign-in's refresh token rotates (Grok OAuth): each refresh revokes the copy
    /// it used, so only the machine holding the slot's refresh lease may refresh it.
    fn rotates(&self, _secret: &Secret) -> bool {
        false
    }
    /// When the sign-in's access token expires, unix seconds: of two copies of one account, the
    /// later one is the newer refresh (sync). `None` for tokens that do not expire.
    fn expires_at(&self, _secret: &Secret) -> Option<i64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_never_shows_in_debug() {
        let s = Secret::new("xai-abcdef1234");
        assert_eq!(format!("{s:?}"), "Secret(…)");
        assert_eq!(s.hint(), "1234");
        assert_eq!(Secret::new("ab").hint(), "ab");
    }
}
