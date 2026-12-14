//! How git gets into the vault repository: HaryX is the repository's own credential helper
//! (`haryx brain git-credential`) and answers with the first way in that works:
//!
//! 1. the WeCoAp GitHub link: the GitHub token Keycloak stored when the user linked the hidden
//!    `github-repo` identity provider, read with the HaryX access token;
//! 2. the `gh` CLI's login (`gh auth token`); gh's token is never copied anywhere;
//! 3. a pasted fine-grained token, kept like other HaryX secrets (Keychain on macOS, sealed files
//!    elsewhere) and synced end-to-end encrypted.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::credentials::{CredentialStore, KeychainBackend, StoreHost, Tunables};
use crate::keychain;
use crate::oauth::http::{self, FetchError};
use crate::paths::PathEnv;
use crate::spawn::{self, RunOptions};

/// The Keycloak identity provider that stores a repository-capable GitHub token.
pub const IDP_ALIAS: &str = "github-repo";
/// The host the helper answers for.
pub const HOST: &str = "github.com";
/// What GitHub takes as the user name for a token over HTTPS.
pub const USERNAME: &str = "x-access-token";
const SECRET_SERVICE: &str = "HaryX-brain";
const SECRET_LABEL: &str = "github-token";
const SECRET_SLOT: &str = "1";
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const GH_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Wecoap,
    Gh,
    Token,
}

impl Way {
    pub fn as_str(self) -> &'static str {
        match self {
            Way::Wecoap => "wecoap",
            Way::Gh => "gh",
            Way::Token => "token",
        }
    }

    /// `wecoap`, `gh` or `token`; anything else is no way.
    pub fn parse(word: &str) -> Option<Way> {
        Way::ALL.into_iter().find(|w| w.as_str() == word)
    }

    /// In the order they are tried when none is chosen.
    pub const ALL: [Way; 3] = [Way::Wecoap, Way::Gh, Way::Token];
}

/// The ways in, each asked only when needed.
pub struct Sources<'a> {
    pub wecoap: Box<dyn Fn() -> Option<String> + 'a>,
    pub gh: Box<dyn Fn() -> Option<String> + 'a>,
    pub token: Box<dyn Fn() -> Option<String> + 'a>,
}

impl Sources<'_> {
    /// The token one way gives, `None` when it gives nothing.
    pub fn token(&self, way: Way) -> Option<String> {
        let source = match way {
            Way::Wecoap => &self.wecoap,
            Way::Gh => &self.gh,
            Way::Token => &self.token,
        };
        source().filter(|t| !t.is_empty())
    }

    /// The chosen way only (a choice never falls back to another GitHub account), else the first
    /// way that answers.
    pub fn pick(&self, chosen: Option<Way>) -> Option<(Way, String)> {
        match chosen {
            Some(way) => self.token(way).map(|t| (way, t)),
            None => Way::ALL
                .into_iter()
                .find_map(|way| self.token(way).map(|t| (way, t))),
        }
    }
}

/// The `key=value` lines git sends a credential helper.
pub fn parse_request(input: &str) -> HashMap<String, String> {
    input
        .lines()
        .take_while(|l| !l.is_empty())
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// The helper's answer to `get`: credentials for HTTPS github.com, nothing for anything else
/// (git then tries no other helper: the vault's config resets them). Returns the way used.
pub fn answer_get(
    request: &HashMap<String, String>,
    sources: &Sources<'_>,
    chosen: Option<Way>,
) -> Option<(Way, String)> {
    let host = request.get("host").map(String::as_str).unwrap_or_default();
    let https = request.get("protocol").map(String::as_str) == Some("https");
    if !https || !host.eq_ignore_ascii_case(HOST) {
        return None;
    }
    let (way, token) = sources.pick(chosen)?;
    Some((way, format!("username={USERNAME}\npassword={token}\n")))
}

/// The token in Keycloak's answer to `GET …/broker/<alias>/token`: a form string
/// (`access_token=…&scope=…`) or, with the provider's JSON format on, a JSON object.
pub fn parse_broker_token(body: &str) -> Option<String> {
    let body = body.trim();
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        return value
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
    }
    body.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == "access_token")
        .map(|(_, v)| v.to_owned())
        .filter(|t| !t.is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BrokerError {
    /// The user has not linked GitHub to their WeCoAp sign-in (or the realm has no such link).
    #[error("GitHub is not linked to your WeCoAp sign-in")]
    NotLinked,
    /// Keycloak could not refresh the stored GitHub token: link again.
    #[error("the WeCoAp GitHub link expired; link it again with 'haryx brain auth --wecoap'")]
    Expired,
    #[error("cannot read the WeCoAp GitHub link: {0}")]
    Fetch(String),
}

/// The stored GitHub token, read with the HaryX access token.
pub fn broker_token(issuer: &str, access_token: &str) -> Result<String, BrokerError> {
    let url = format!("{}/broker/{IDP_ALIAS}/token", issuer.trim_end_matches('/'));
    let auth = format!("Bearer {access_token}");
    match http::get(&url, &[("authorization", &auth)], HTTP_TIMEOUT) {
        Ok(resp) => parse_broker_token(&String::from_utf8_lossy(&resp.body))
            .ok_or_else(|| BrokerError::Fetch("the answer held no token".into())),
        Err(FetchError::Http { status: 502, .. }) => Err(BrokerError::Expired),
        Err(FetchError::Http {
            status: 400 | 403 | 404,
            ..
        }) => Err(BrokerError::NotLinked),
        Err(e) => Err(BrokerError::Fetch(e.to_string())),
    }
}

/// `gh auth token --hostname github.com`, when gh is installed and signed in.
pub fn gh_token() -> Option<String> {
    let opts = RunOptions {
        env: vec![("PATH".into(), super::git::search_path())],
        timeout: Some(GH_TIMEOUT),
        ..RunOptions::default()
    };
    let out = spawn::run(&["gh", "auth", "token", "--hostname", HOST], &opts).ok()?;
    let token = out.stdout.trim();
    (out.success() && !token.is_empty()).then(|| token.to_owned())
}

/// A pasted token must look like one: one word, no spaces.
pub fn validate_token(token: &str) -> Result<String, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("no token given".into());
    }
    if token.chars().any(char::is_whitespace) || token.len() < 20 {
        return Err("that does not look like a GitHub token".into());
    }
    Ok(token.to_owned())
}

/// A pasted token, kept like other HaryX secrets: the GitHub token, or a connection's (Notion's
/// integration token, the Excalidraw+ API key), each under its own label.
pub struct TokenStore {
    secrets: CredentialStore,
    label: &'static str,
}

impl TokenStore {
    /// The GitHub token.
    pub fn at(store_root: &Path, env: &PathEnv, keychain: Arc<dyn KeychainBackend>) -> Self {
        TokenStore::labelled(store_root, env, keychain, SECRET_LABEL)
    }

    /// A connection's token, `<service>-token`.
    pub fn labelled(
        store_root: &Path,
        env: &PathEnv,
        keychain: Arc<dyn KeychainBackend>,
        label: &'static str,
    ) -> Self {
        let root = store_root.join("brain");
        let host = StoreHost {
            platform: env.os,
            credentials_dir: root.join("credentials"),
            sequence_file: root.join("config.json"),
            backup_service: SECRET_SERVICE.into(),
            keychain_account: keychain::keychain_account_name(),
            env: env.clone(),
        };
        TokenStore {
            secrets: CredentialStore::with_keychain(host, keychain, Tunables::default()),
            label,
        }
    }

    /// The token, `None` when none is kept or it cannot be read.
    pub fn get(&self) -> Option<String> {
        let (token, unreadable) =
            self.secrets
                .read_account_credentials_ex(SECRET_SLOT, self.label, false);
        (!unreadable && !token.is_empty()).then_some(token)
    }

    pub fn set(&self, token: &str) -> crate::Result<()> {
        self.secrets
            .write_account_credentials(SECRET_SLOT, self.label, token)
    }

    pub fn clear(&self) {
        self.secrets
            .delete_account_credentials(SECRET_SLOT, self.label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::test_support::FakeKeychain;

    fn sources<'a>(
        wecoap: Option<&'a str>,
        gh: Option<&'a str>,
        token: Option<&'a str>,
    ) -> Sources<'a> {
        Sources {
            wecoap: Box::new(move || wecoap.map(str::to_owned)),
            gh: Box::new(move || gh.map(str::to_owned)),
            token: Box::new(move || token.map(str::to_owned)),
        }
    }

    fn request(text: &str) -> HashMap<String, String> {
        parse_request(text)
    }

    #[test]
    fn the_first_way_that_answers_wins() {
        let req = request("protocol=https\nhost=github.com\npath=a/b.git\n\n");
        let (way, reply) =
            answer_get(&req, &sources(None, Some("gho_1"), Some("pat")), None).unwrap();
        assert_eq!(way, Way::Gh);
        assert_eq!(reply, "username=x-access-token\npassword=gho_1\n");
        let (way, _) = answer_get(&req, &sources(Some("w"), Some("g"), None), None).unwrap();
        assert_eq!(way, Way::Wecoap);
        let (way, _) = answer_get(&req, &sources(Some(""), None, Some("pat")), None).unwrap();
        assert_eq!(way, Way::Token);
        assert_eq!(answer_get(&req, &sources(None, None, None), None), None);
    }

    #[test]
    fn a_chosen_way_is_the_only_one_asked() {
        let req = request("protocol=https\nhost=github.com\n\n");
        let all = sources(Some("w"), Some("g"), Some("t"));
        let (way, reply) = answer_get(&req, &all, Some(Way::Token)).unwrap();
        assert_eq!(way, Way::Token);
        assert!(reply.contains("password=t\n"));
        let no_gh = sources(Some("w"), None, Some("t"));
        assert_eq!(answer_get(&req, &no_gh, Some(Way::Gh)), None);
    }

    #[test]
    fn ways_parse_from_their_words() {
        for way in Way::ALL {
            assert_eq!(Way::parse(way.as_str()), Some(way));
        }
        assert_eq!(Way::parse("auto"), None);
        assert_eq!(Way::parse(""), None);
    }

    #[test]
    fn other_hosts_and_plain_http_get_nothing() {
        let all = sources(Some("w"), Some("g"), Some("t"));
        assert_eq!(
            answer_get(&request("protocol=https\nhost=gitlab.com\n"), &all, None),
            None
        );
        assert_eq!(
            answer_get(&request("protocol=http\nhost=github.com\n"), &all, None),
            None
        );
    }

    #[test]
    fn broker_answers_in_both_formats() {
        assert_eq!(
            parse_broker_token("access_token=gho_abc&scope=repo&token_type=bearer").as_deref(),
            Some("gho_abc")
        );
        assert_eq!(
            parse_broker_token(
                r#"{"access_token":"ghu_x","refresh_token":"r","accessTokenExpiration":1}"#
            )
            .as_deref(),
            Some("ghu_x")
        );
        assert_eq!(parse_broker_token("error=nope"), None);
        assert_eq!(parse_broker_token("{}"), None);
    }

    #[test]
    fn pasted_tokens_are_one_word() {
        assert!(validate_token("  github_pat_11ABCDEFG0123456789_xyz\n").is_ok());
        assert!(validate_token("").is_err());
        assert!(validate_token("two words here and more words").is_err());
        assert!(validate_token("short").is_err());
    }

    #[test]
    fn the_pasted_token_is_kept_and_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let env = PathEnv::with_home(dir.path());
        let store = TokenStore::at(dir.path(), &env, Arc::new(FakeKeychain::default()));
        assert_eq!(store.get(), None);
        store.set("github_pat_0123456789abcdefghij").unwrap();
        assert_eq!(
            store.get().as_deref(),
            Some("github_pat_0123456789abcdefghij")
        );
        store.clear();
        assert_eq!(store.get(), None);
    }
}
