//! A sign-in kept in the OS keychain (Copilot, Zed).
//!
//! An [`Item`] says where: a macOS generic password (by service) or internet password (by server),
//! a Windows Credential Manager generic credential (by target), or a Linux Secret Service item (by
//! attributes). The account name filed with the item (Zed's user id) is part of the value, as
//! [`KeychainEntry::account`]; the live text an adapter sees is the entry as compact JSON
//! (`{"account":…,"password":…}`).
//!
//! The replaced entry is kept in a HaryX-owned item ([`Item::previous_for`]) until forgotten.

mod linux;
mod mac;
mod windows;

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::LiveStore;
use crate::error::{Error, Result};

/// Where a tool keeps its keychain sign-in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    /// macOS generic password, found by service (Copilot: `copilot-cli`).
    MacGeneric { service: String },
    /// macOS internet password, found by server (Zed: `https://zed.dev`).
    MacInternet { server: String },
    /// Windows Credential Manager generic credential, by target (Zed: `zed:url=https://zed.dev`).
    WinGeneric { target: String, blob: Blob },
    /// Linux Secret Service item: found by `attributes`, the account in `account_attribute`.
    SecretService {
        label: String,
        attributes: Vec<(String, String)>,
        account_attribute: String,
    },
}

/// How a Windows credential's blob encodes its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blob {
    Utf8,
    /// UTF-16 little-endian, as the `keyring` crate writes.
    Utf16,
}

impl Item {
    /// The HaryX-owned item that keeps the entry a swap replaced, on this OS.
    pub fn previous_for(tag: &str) -> Item {
        if cfg!(target_os = "macos") {
            Item::MacGeneric {
                service: format!("haryx-previous-{tag}"),
            }
        } else if cfg!(windows) {
            Item::WinGeneric {
                target: format!("haryx-previous:{tag}"),
                blob: Blob::Utf8,
            }
        } else {
            Item::SecretService {
                label: format!("HaryX previous {tag} sign-in"),
                attributes: vec![("haryx-previous".into(), tag.into())],
                account_attribute: "account".into(),
            }
        }
    }
}

/// One keychain entry: the account it is filed under, and its secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeychainEntry {
    pub account: String,
    pub password: String,
}

impl fmt::Debug for KeychainEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeychainEntry")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

impl KeychainEntry {
    /// The live text of this entry.
    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Result<Self> {
        serde_json::from_str(text)
            .map_err(|_| Error::Validation("not a keychain sign-in HaryX saved".into()))
    }
}

/// The keychain operations a [`LiveKeychain`] needs. [`system`] on a real machine,
/// [`MemoryKeychain`] in tests.
pub trait KeychainOps: Send + Sync {
    /// The entry of `item`, `None` when absent.
    fn find(&self, item: &Item) -> Result<Option<KeychainEntry>>;
    /// Make `entry` the only entry of `item` (any other account's entry is removed).
    fn store(&self, item: &Item, entry: &KeychainEntry) -> Result<()>;
    /// Remove every entry of `item`; absent is fine.
    fn delete(&self, item: &Item) -> Result<()>;
}

/// This OS's keychain.
pub fn system() -> Arc<dyn KeychainOps> {
    Arc::new(SystemKeychain)
}

/// The OS keychain: each [`Item`] kind works on its own OS only.
pub struct SystemKeychain;

fn wrong_os(item: &Item) -> Error {
    Error::Credential(format!("{item:?} is not a keychain item on this OS"))
}

impl KeychainOps for SystemKeychain {
    fn find(&self, item: &Item) -> Result<Option<KeychainEntry>> {
        match item {
            Item::MacGeneric { .. } | Item::MacInternet { .. } => mac::find(item),
            Item::WinGeneric { target, blob } => windows::find(target, *blob),
            Item::SecretService { .. } => linux::find(item),
        }
        .and_then(|found| found.ok_or_else(|| wrong_os(item)))
    }

    fn store(&self, item: &Item, entry: &KeychainEntry) -> Result<()> {
        match item {
            Item::MacGeneric { .. } | Item::MacInternet { .. } => mac::store(item, entry),
            Item::WinGeneric { target, blob } => windows::store(target, *blob, entry),
            Item::SecretService { .. } => linux::store(item, entry),
        }
        .and_then(|done| done.ok_or_else(|| wrong_os(item)))
    }

    fn delete(&self, item: &Item) -> Result<()> {
        match item {
            Item::MacGeneric { .. } | Item::MacInternet { .. } => mac::delete(item),
            Item::WinGeneric { target, .. } => windows::delete(target),
            Item::SecretService { .. } => linux::delete(item),
        }
        .and_then(|done| done.ok_or_else(|| wrong_os(item)))
    }
}

/// A live sign-in in one keychain item, with its previous value in another.
pub struct LiveKeychain {
    ops: Arc<dyn KeychainOps>,
    item: Item,
    previous: Item,
}

impl LiveKeychain {
    /// `tag` names the previous-value item (the provider's name).
    pub fn new(ops: Arc<dyn KeychainOps>, item: Item, tag: &str) -> Self {
        LiveKeychain {
            ops,
            item,
            previous: Item::previous_for(tag),
        }
    }

    pub fn item(&self) -> &Item {
        &self.item
    }

    /// The live entry, typed.
    pub fn entry(&self) -> Result<Option<KeychainEntry>> {
        self.ops.find(&self.item)
    }

    fn keep_previous(&self) -> Result<()> {
        if let Some(old) = self.ops.find(&self.item)? {
            let kept = KeychainEntry {
                account: "haryx".into(),
                password: old.to_text(),
            };
            self.ops.store(&self.previous, &kept)?;
        }
        Ok(())
    }
}

impl LiveStore for LiveKeychain {
    fn read(&self) -> Result<Option<String>> {
        Ok(self.entry()?.map(|e| e.to_text()))
    }

    fn write(&self, value: &str) -> Result<()> {
        let entry = KeychainEntry::from_text(value)?;
        self.keep_previous()?;
        self.ops.store(&self.item, &entry)
    }

    fn clear(&self) -> Result<()> {
        self.keep_previous()?;
        self.ops.delete(&self.item)
    }

    fn previous(&self) -> Result<Option<String>> {
        Ok(self.ops.find(&self.previous)?.map(|kept| kept.password))
    }

    fn forget_previous(&self) -> Result<()> {
        self.ops.delete(&self.previous)
    }
}

/// An in-memory keychain for tests: one entry per item.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct MemoryKeychain {
    pub items: std::sync::Mutex<std::collections::HashMap<Item, KeychainEntry>>,
}

#[cfg(test)]
impl KeychainOps for MemoryKeychain {
    fn find(&self, item: &Item) -> Result<Option<KeychainEntry>> {
        Ok(self.items.lock().unwrap().get(item).cloned())
    }

    fn store(&self, item: &Item, entry: &KeychainEntry) -> Result<()> {
        self.items
            .lock()
            .unwrap()
            .insert(item.clone(), entry.clone());
        Ok(())
    }

    fn delete(&self, item: &Item) -> Result<()> {
        self.items.lock().unwrap().remove(item);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zed() -> (Arc<MemoryKeychain>, LiveKeychain) {
        let ops = Arc::new(MemoryKeychain::default());
        let item = Item::MacInternet {
            server: "https://zed.dev".into(),
        };
        let live = LiveKeychain::new(ops.clone(), item, "zed");
        (ops, live)
    }

    fn entry(account: &str, password: &str) -> String {
        KeychainEntry {
            account: account.into(),
            password: password.into(),
        }
        .to_text()
    }

    #[test]
    fn a_write_replaces_the_entry_and_keeps_the_old_one() {
        let (_ops, live) = zed();
        assert_eq!(live.read().unwrap(), None);
        live.write(&entry("1", "a")).unwrap();
        live.write(&entry("2", "b")).unwrap();
        let now = live.entry().unwrap().unwrap();
        assert_eq!((now.account.as_str(), now.password.as_str()), ("2", "b"));
        assert_eq!(live.previous().unwrap(), Some(entry("1", "a")));
        live.forget_previous().unwrap();
        assert_eq!(live.previous().unwrap(), None);
    }

    #[test]
    fn clear_removes_the_entry_and_keeps_it() {
        let (ops, live) = zed();
        live.write(&entry("1", "a")).unwrap();
        live.clear().unwrap();
        assert_eq!(live.read().unwrap(), None);
        assert_eq!(live.previous().unwrap(), Some(entry("1", "a")));
        assert_eq!(ops.items.lock().unwrap().len(), 1, "only the previous item");
    }

    #[test]
    fn text_that_is_not_an_entry_is_refused_before_anything_changes() {
        let (_ops, live) = zed();
        live.write(&entry("1", "a")).unwrap();
        assert!(live.write("plain token").is_err());
        assert_eq!(live.read().unwrap(), Some(entry("1", "a")));
    }

    #[test]
    fn an_entry_never_shows_its_password_in_debug() {
        let e = KeychainEntry::from_text(&entry("7", "gho_secret")).unwrap();
        let shown = format!("{e:?}");
        assert!(
            shown.contains('7') && !shown.contains("gho_secret"),
            "{shown}"
        );
    }
}
