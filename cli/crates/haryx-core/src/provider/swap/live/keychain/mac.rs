//! macOS: generic and internet passwords, through `security` ([`crate::keychain::Security`]).
//! `Ok(None)` from each function means "not this OS".

use super::{Item, KeychainEntry};
use crate::error::Result;

/// The most items of one name [`delete`] removes, so a stuck delete cannot loop.
#[cfg(target_os = "macos")]
const MAX_ITEMS: usize = 8;

#[cfg(target_os = "macos")]
fn class(item: &Item) -> (crate::keychain::ItemClass, &str) {
    use crate::keychain::ItemClass;
    match item {
        Item::MacInternet { server } => (ItemClass::Internet, server),
        Item::MacGeneric { service } => (ItemClass::Generic, service),
        _ => unreachable!("only macOS items reach mac.rs"),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn find(item: &Item) -> Result<Option<Option<KeychainEntry>>> {
    let sec = crate::keychain::Security::system();
    let (class, name) = class(item);
    let Some(account) = sec.find_item_account(class, name)? else {
        return Ok(Some(None));
    };
    let password = sec.get_item_password(class, name, &account)?;
    Ok(Some(
        password.map(|password| KeychainEntry { account, password }),
    ))
}

#[cfg(target_os = "macos")]
pub(super) fn store(item: &Item, entry: &KeychainEntry) -> Result<Option<()>> {
    let sec = crate::keychain::Security::system();
    let (class, name) = class(item);
    // Another account's entry would shadow the new one for a tool that finds by name alone.
    if let Some(account) = sec.find_item_account(class, name)?
        && account != entry.account
    {
        delete(item)?;
    }
    sec.set_item_password(class, name, &entry.account, &entry.password)?;
    Ok(Some(()))
}

#[cfg(target_os = "macos")]
pub(super) fn delete(item: &Item) -> Result<Option<()>> {
    let sec = crate::keychain::Security::system();
    let (class, name) = class(item);
    for _ in 0..MAX_ITEMS {
        let Some(account) = sec.find_item_account(class, name)? else {
            return Ok(Some(()));
        };
        sec.delete_item_password(class, name, &account)?;
    }
    Err(crate::error::Error::Credential(format!(
        "could not clear the Keychain items of {name}"
    )))
}

#[cfg(not(target_os = "macos"))]
pub(super) fn find(_item: &Item) -> Result<Option<Option<KeychainEntry>>> {
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
pub(super) fn store(_item: &Item, _entry: &KeychainEntry) -> Result<Option<()>> {
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
pub(super) fn delete(_item: &Item) -> Result<Option<()>> {
    Ok(None)
}
