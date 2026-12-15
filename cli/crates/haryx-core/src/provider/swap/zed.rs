//! Zed: the `https://zed.dev` keychain item (macOS internet password, Windows target
//! `zed:url=https://zed.dev`, Linux Secret Service). No network calls. Task 6.
//!
//! Facts (zed `crates/client/src/client.rs` and gpui's platform keychains, read for facts only):
//! Zed files its sign-in under its `credentials_url` setting, which defaults to `server_url`
//! (`https://zed.dev`). The account is the numeric user id, the password the access token.
//! - macOS: internet password, server = the URL, account = user id.
//! - Windows: generic credential, target `zed:url=<url>`, `UserName` = user id, blob = the
//!   token's UTF-8 bytes.
//! - Linux: Secret Service item labelled `zed-github-account`, attributes `url` and `username`.
//!
//! Only the default URL is supported: a `credentials_url` setting, `ZED_SERVER_URL` (staging,
//! development) or `ZED_IMPERSONATE` (development only; Zed then ignores the keychain) are not.
//!
//! Zed's terms forbid reaching its non-public APIs, so this adapter makes no network calls: no
//! plan, no usage, no refresh (tokens have no client-side expiry), no auto-switch. Zed reads the
//! item only at start, so a switch needs Zed closed or `--reopen`.

use std::sync::Arc;

use super::live::LiveStore;
use super::live::keychain::{self, Blob, Item, KeychainEntry, KeychainOps, LiveKeychain};
use super::tool::{AppInfo, Credential, Identity, Secret, SignIn, Tool};
use crate::error::{Error, Result};
use crate::paths::PathEnv;
use crate::provider::Provider;

/// Zed's default `server_url`, the key of its keychain item.
const SERVER_URL: &str = "https://zed.dev";
/// The label Zed gives its Secret Service item on Linux.
const LINUX_LABEL: &str = "zed-github-account";

/// The Zed app. The macOS binary is `zed` inside `Zed.app`; Windows runs `Zed.exe`; Linux
/// installs `zed-editor` behind a `zed` launcher. `launch` uses Zed's `zed` command, which the
/// Windows and Linux installers put on `PATH`.
const ZED_APP: AppInfo = AppInfo {
    name: "Zed",
    processes: &["zed", "zed-editor"],
    mac_bundle: Some("dev.zed.Zed"),
    launch: &["zed"],
};

/// The Zed adapter for this machine.
pub fn tool(_env: &PathEnv) -> Result<Box<dyn Tool>> {
    Ok(Box::new(Zed::new(keychain::system(), live_item())))
}

/// Zed's keychain item on this OS.
fn live_item() -> Item {
    if cfg!(target_os = "macos") {
        Item::MacInternet {
            server: SERVER_URL.into(),
        }
    } else if cfg!(windows) {
        Item::WinGeneric {
            target: format!("zed:url={SERVER_URL}"),
            blob: Blob::Utf8,
        }
    } else {
        Item::SecretService {
            label: LINUX_LABEL.into(),
            attributes: vec![("url".into(), SERVER_URL.into())],
            account_attribute: "username".into(),
        }
    }
}

/// Zed's single live sign-in, in the OS keychain.
struct Zed {
    live: LiveKeychain,
}

impl Zed {
    fn new(ops: Arc<dyn KeychainOps>, item: Item) -> Self {
        Zed {
            live: LiveKeychain::new(ops, item, "zed"),
        }
    }
}

/// The user id of a Zed sign-in, after checking it is one Zed can use: a numeric id (Zed drops
/// an item whose account does not parse as one) and a non-empty token.
fn user_id(entry: &KeychainEntry) -> Result<String> {
    let id = entry.account.trim();
    if id.is_empty() || id.parse::<u64>().is_err() {
        return Err(Error::Validation(
            "the Zed sign-in has no numeric user id".into(),
        ));
    }
    if entry.password.trim().is_empty() {
        return Err(Error::Validation(
            "the Zed sign-in has no access token".into(),
        ));
    }
    Ok(id.to_owned())
}

impl Tool for Zed {
    fn provider(&self) -> Provider {
        Provider::Zed
    }

    fn read_live(&self) -> Result<Option<Secret>> {
        Ok(self.live.read()?.map(Secret::new))
    }

    fn write_live(&self, secret: &Secret) -> Result<()> {
        // Refuse text Zed could not read before the live item changes.
        self.identity(secret)?;
        self.live.write(secret.expose())
    }

    fn clear_live(&self) -> Result<()> {
        self.live.clear()
    }

    fn forget_previous(&self) -> Result<()> {
        self.live.forget_previous()
    }

    fn identity(&self, secret: &Secret) -> Result<Identity> {
        let entry = KeychainEntry::from_text(secret.expose())?;
        let id = user_id(&entry)?;
        Ok(Identity {
            key: id.clone(),
            email: Some(id),
            plan: None,
            credential: Credential::Oauth,
            key_hint: None,
        })
    }

    fn app(&self) -> Option<AppInfo> {
        Some(ZED_APP)
    }

    fn follows(&self) -> &'static [&'static str] {
        &["app"]
    }

    fn sign_in(&self) -> SignIn {
        SignIn::OpenApp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::swap::live::keychain::MemoryKeychain;

    fn zed() -> (Arc<MemoryKeychain>, Zed) {
        let ops = Arc::new(MemoryKeychain::default());
        (ops.clone(), Zed::new(ops, live_item()))
    }

    fn sign_in(id: &str, token: &str) -> Secret {
        Secret::new(
            KeychainEntry {
                account: id.into(),
                password: token.into(),
            }
            .to_text(),
        )
    }

    /// What Zed itself would have written to its item.
    fn zed_writes(ops: &MemoryKeychain, id: &str, token: &str) {
        ops.store(
            &live_item(),
            &KeychainEntry {
                account: id.into(),
                password: token.into(),
            },
        )
        .unwrap();
    }

    #[test]
    fn the_item_is_zeds_own_on_this_os() {
        let item = live_item();
        if cfg!(target_os = "macos") {
            assert_eq!(
                item,
                Item::MacInternet {
                    server: "https://zed.dev".into()
                }
            );
        } else if cfg!(windows) {
            assert_eq!(
                item,
                Item::WinGeneric {
                    target: "zed:url=https://zed.dev".into(),
                    blob: Blob::Utf8
                }
            );
        } else {
            assert_eq!(
                item,
                Item::SecretService {
                    label: "zed-github-account".into(),
                    attributes: vec![("url".into(), "https://zed.dev".into())],
                    account_attribute: "username".into(),
                }
            );
        }
    }

    #[test]
    fn signed_out_reads_nothing() {
        let (_ops, zed) = zed();
        assert_eq!(zed.read_live().unwrap(), None);
    }

    #[test]
    fn identity_is_the_user_id_with_no_plan() {
        let (ops, zed) = zed();
        zed_writes(&ops, "4242", "tok-a");
        let live = zed.read_live().unwrap().unwrap();
        let id = zed.identity(&live).unwrap();
        assert_eq!(id.key, "4242");
        assert_eq!(id.email.as_deref(), Some("4242"));
        assert_eq!(id.plan, None);
        assert_eq!(id.credential, Credential::Oauth);
        assert_eq!(id.key_hint, None);
    }

    #[test]
    fn sign_ins_zed_cannot_use_have_no_identity() {
        let (_ops, zed) = zed();
        for bad in [
            Secret::new("plain token"),
            sign_in("", "tok"),
            sign_in("octocat", "tok"),
            sign_in("4242", ""),
        ] {
            assert!(zed.identity(&bad).is_err());
        }
    }

    #[test]
    fn a_swap_writes_zeds_item_and_keeps_the_old_one() {
        let (ops, zed) = zed();
        zed_writes(&ops, "1", "tok-a");
        zed.write_live(&sign_in("2", "tok-b")).unwrap();

        let now = ops.find(&live_item()).unwrap().unwrap();
        assert_eq!(
            (now.account.as_str(), now.password.as_str()),
            ("2", "tok-b")
        );
        assert_eq!(
            zed.live.previous().unwrap(),
            Some(sign_in("1", "tok-a").expose().to_owned())
        );

        zed.forget_previous().unwrap();
        assert_eq!(zed.live.previous().unwrap(), None);
    }

    #[test]
    fn a_bad_sign_in_never_replaces_the_live_one() {
        let (ops, zed) = zed();
        zed_writes(&ops, "1", "tok-a");
        assert!(zed.write_live(&sign_in("not-a-number", "x")).is_err());
        assert_eq!(zed.read_live().unwrap(), Some(sign_in("1", "tok-a")));
    }

    #[test]
    fn clear_removes_the_item() {
        let (ops, zed) = zed();
        zed_writes(&ops, "1", "tok-a");
        zed.clear_live().unwrap();
        assert_eq!(zed.read_live().unwrap(), None);
    }

    #[test]
    fn zed_is_an_app_that_signs_in_itself_with_no_usage() {
        let (_ops, zed) = zed();
        let app = zed.app().unwrap();
        assert_eq!(app.name, "Zed");
        assert_eq!(app.mac_bundle, Some("dev.zed.Zed"));
        assert!(app.processes.contains(&"zed"));
        assert_eq!(zed.sign_in(), SignIn::OpenApp);
        assert_eq!(zed.follows(), &["app"]);
        assert!(zed.cli_processes().is_empty());
        let live = sign_in("1", "tok");
        assert_eq!(zed.usage(&live).unwrap(), None);
        assert!(!zed.needs_refresh(&live, 0));
        assert!(zed.refresh(&live, 0).is_err());
        assert_eq!(zed.api_key("k").unwrap(), None);
    }

    #[test]
    fn the_adapter_is_registered() {
        let env = PathEnv::with_home(std::env::temp_dir());
        let tool = crate::provider::swap::tool_for(Provider::Zed, &env)
            .unwrap()
            .unwrap();
        assert_eq!(tool.provider(), Provider::Zed);
    }
}
