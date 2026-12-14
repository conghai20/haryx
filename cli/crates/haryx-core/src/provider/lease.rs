//! Which of a user's machines refreshes each slot of a tool whose refresh tokens rotate (Codex
//! ChatGPT sign-ins, Grok OAuth; `docs/codex-plan.md` Sync, `docs/new-providers-plan.md` Sync).
//!
//! A refresh revokes every other copy of the refresh token, so only one machine may refresh an
//! account. The lease lives in the account's end-to-end encrypted sync row, written with the
//! server's compare-and-swap on the row version; sync copies what it last read into
//! `refresh-leases.json` here, by identity key: `{"by": machine, "mine": bool, "until": unix
//! seconds, "confirmed": bool}`. A lease is `confirmed` only once the server returned it; a claim
//! made here alone never allows a refresh. Without sync there is no entry, and this machine
//! refreshes as before.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::fsutil;
use crate::provider::codex::store::{Account, CodexStore};

const FILE: &str = "refresh-leases.json";
/// How long a lease lasts without a renewal. Syncs run every 15 minutes in the apps.
pub const LEASE_TTL_S: i64 = 6 * 3600;
/// A holder renews once less than this is left, so a sync does not write the row every time.
pub const RENEW_BELOW_S: i64 = LEASE_TTL_S / 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    /// The machine id of the holder.
    pub by: String,
    /// Whether this machine holds it.
    pub mine: bool,
    pub until: i64,
    /// Whether the sync server returned this lease as recorded. A claim made only here is not:
    /// another machine may have claimed the same slot in the same window.
    #[serde(default)]
    pub confirmed: bool,
}

pub type Leases = BTreeMap<String, Lease>;

/// A provider store that keeps `refresh-leases.json` in its folder.
pub trait LeaseHost {
    fn lease_dir(&self) -> &Path;
}

/// A slot whose lease is looked up by its identity key (never the token).
pub trait LeaseSlot {
    fn lease_key(&self) -> String;
}

impl LeaseHost for CodexStore {
    fn lease_dir(&self) -> &Path {
        self.root()
    }
}

impl LeaseSlot for Account {
    fn lease_key(&self) -> String {
        self.identity_key()
    }
}

pub fn read<S: LeaseHost + ?Sized>(store: &S) -> Leases {
    std::fs::read_to_string(store.lease_dir().join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Record (or forget, with `None`) the lease of one identity.
pub fn record<S: LeaseHost + ?Sized>(
    store: &S,
    identity_key: &str,
    lease: Option<Lease>,
) -> crate::Result<()> {
    let mut leases = read(store);
    if leases.get(identity_key) == lease.as_ref() {
        return Ok(());
    }
    match lease {
        Some(lease) => leases.insert(identity_key.to_owned(), lease),
        None => leases.remove(identity_key),
    };
    std::fs::create_dir_all(store.lease_dir())?;
    let text = serde_json::to_string_pretty(&leases)?;
    fsutil::atomic_write_text(
        &store.lease_dir().join(FILE),
        &text,
        fsutil::WriteOptions::default(),
    )?;
    Ok(())
}

/// Whether this machine may refresh `account` now: not while another machine holds its lease, nor
/// on a claim of its own the server has not confirmed yet. Without sync there is no lease and
/// nothing blocks; any lease that has lapsed blocks nothing either.
pub fn may_refresh<S: LeaseHost + ?Sized, A: LeaseSlot + ?Sized>(
    store: &S,
    account: &A,
    now: i64,
) -> bool {
    match read(store).get(&account.lease_key()) {
        Some(lease) => (lease.mine && lease.confirmed) || lease.until <= now,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::codex::store::tests::{auth, store};

    #[test]
    fn another_machines_live_lease_blocks_the_refresh_until_it_lapses() {
        let (_sb, s) = store();
        let (a, _) = s.save(&auth("a@x.com", "a1"), None, None, 1).unwrap();
        assert!(may_refresh(&s, &a, 100), "no sync: refresh as before");
        let theirs = Lease {
            by: "other".into(),
            mine: false,
            until: 200,
            confirmed: true,
        };
        record(&s, &a.identity_key(), Some(theirs)).unwrap();
        assert!(!may_refresh(&s, &a, 100));
        assert!(may_refresh(&s, &a, 200), "a lapsed lease blocks nothing");
        let claimed = Lease {
            by: "me".into(),
            mine: true,
            until: 200,
            confirmed: false,
        };
        record(&s, &a.identity_key(), Some(claimed.clone())).unwrap();
        assert!(!may_refresh(&s, &a, 100), "a claim only made here");
        let mine = Lease {
            confirmed: true,
            ..claimed
        };
        record(&s, &a.identity_key(), Some(mine)).unwrap();
        assert!(may_refresh(&s, &a, 100));
        record(&s, &a.identity_key(), None).unwrap();
        assert!(read(&s).is_empty());
    }
}
