//! What the three-way merge must not decide for a swap tool's row (`sync/swap.rs`): which copy of
//! the sign-in is newer, and which machine holds the refresh lease of a rotating one (Grok OAuth).
//!
//! - **The sign-in** moves as one ([`SIGN_IN`]): for a rotating sign-in the copy whose access
//!   token expires later (the later refresh) wins, then the higher `rev`; for a static token
//!   (Copilot, Zed, Grok API keys) the higher `rev` alone.
//! - **The lease** (`leaseBy`, `leaseUntil`, `leaseLive`; rotating rows only), as Codex keeps it
//!   ([`super::codex::pick_lease`]), with one rule more: a machine where the account is the live
//!   sign-in takes the lease (`leaseLive`), because the tool there refreshes it whatever HaryX
//!   says, so no other machine may refresh its parked copy. Two machines using it live at once is
//!   the known limit: neither takes it from the other, and one of them gets signed out.

use serde_json::Value;

use super::codex::{LEASE_BY, LEASE_UNTIL, pick_lease};
use super::merge::Values;
use crate::provider::lease::{LEASE_TTL_S, RENEW_BELOW_S};

pub(super) const LEASE_LIVE: &str = "leaseLive";
pub(super) const ROTATES: &str = "rotates";
pub(super) const EXPIRES_AT: &str = "expiresAt";
/// The fields of one copy of the sign-in.
const SIGN_IN: [&str; 9] = [
    "token",
    "rev",
    "signedIn",
    "credential",
    "email",
    "plan",
    "keyHint",
    ROTATES,
    EXPIRES_AT,
];

fn rev(v: &Values) -> u64 {
    v.get("rev").and_then(Value::as_u64).unwrap_or(0)
}

pub(super) fn rotates(v: &Values) -> bool {
    v.get(ROTATES).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn expires_at(v: &Values) -> Option<i64> {
    v.get(EXPIRES_AT).and_then(Value::as_i64)
}

/// The order of two copies: the later refresh for rotating sign-ins, then `rev`.
fn rank(a: &Values, b: &Values) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let by_refresh = match (rotates(a) && rotates(b), expires_at(a), expires_at(b)) {
        (true, Some(x), Some(y)) => x.cmp(&y),
        _ => Ordering::Equal,
    };
    by_refresh.then_with(|| rev(a).cmp(&rev(b)))
}

fn copy_sign_in(from: &Values, to: &mut Values) {
    for field in SIGN_IN {
        match from.get(field) {
            Some(value) => to.insert(field.to_owned(), value.clone()),
            None => to.remove(field),
        };
    }
}

/// The lease the row should carry: `(holder, until, live)`.
pub(super) fn pick(theirs: &Values, me: &str, live_here: bool, now: i64) -> (String, i64, bool) {
    let by = theirs.get(LEASE_BY).and_then(Value::as_str);
    let until = theirs.get(LEASE_UNTIL).and_then(Value::as_i64).unwrap_or(0);
    let their_live = theirs
        .get(LEASE_LIVE)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !live_here {
        let (by, until) = pick_lease(theirs, me, now);
        let live = by != me && their_live;
        return (by, until, live);
    }
    match by {
        Some(by) if by != me && until > now && their_live => (by.to_owned(), until, true),
        Some(by) if by == me && until - now >= RENEW_BELOW_S => (me.to_owned(), until, true),
        _ => (me.to_owned(), now + LEASE_TTL_S, true),
    }
}

/// Both copies as the merge should see them: the newer sign-in on both sides and, for a rotating
/// one, one lease. `live_here`: the account is the tool's live sign-in on this machine.
pub(super) fn resolve(
    mine: &Values,
    theirs: &Values,
    me: &str,
    live_here: bool,
    now: i64,
) -> (Values, Values) {
    let (mut mine, mut theirs) = (mine.clone(), theirs.clone());
    match rank(&mine, &theirs) {
        std::cmp::Ordering::Greater => copy_sign_in(&mine, &mut theirs),
        std::cmp::Ordering::Less => copy_sign_in(&theirs, &mut mine),
        std::cmp::Ordering::Equal => {}
    }
    if rotates(&theirs) {
        let (by, until, live) = pick(&theirs, me, live_here, now);
        for side in [&mut mine, &mut theirs] {
            side.insert(LEASE_BY.to_owned(), by.clone().into());
            side.insert(LEASE_UNTIL.to_owned(), until.into());
            side.insert(LEASE_LIVE.to_owned(), live.into());
        }
    } else {
        for side in [&mut mine, &mut theirs] {
            for field in [LEASE_BY, LEASE_UNTIL, LEASE_LIVE] {
                side.remove(field);
            }
        }
    }
    (mine, theirs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn row(v: serde_json::Value) -> Values {
        serde_json::from_value(v).unwrap()
    }

    fn grok(token: &str, rev: u64, expires: i64, lease: (&str, i64, bool)) -> Values {
        row(serde_json::json!({
            "provider": "grok", "credential": "oauth", "token": token, "rev": rev,
            "rotates": true, "expiresAt": expires,
            "leaseBy": lease.0, "leaseUntil": lease.1, "leaseLive": lease.2,
        }))
    }

    fn lease_of(v: &Values) -> (String, i64, bool) {
        (
            v[LEASE_BY].as_str().unwrap().to_owned(),
            v[LEASE_UNTIL].as_i64().unwrap(),
            v[LEASE_LIVE].as_bool().unwrap(),
        )
    }

    #[test]
    fn the_later_refresh_wins_over_a_higher_rev() {
        let mine = grok("late", 2, NOW + 3600, ("me", NOW + LEASE_TTL_S, false));
        let theirs = grok("early", 7, NOW + 60, ("me", NOW + LEASE_TTL_S, false));
        let (l, t) = resolve(&mine, &theirs, "me", false, NOW);
        assert_eq!(
            (l["token"].clone(), t["token"].clone()),
            ("late".into(), "late".into())
        );
        assert_eq!(t["rev"], 2);
    }

    #[test]
    fn static_tokens_go_by_rev_and_carry_no_lease() {
        let copilot = |token: &str, rev: u64| {
            row(serde_json::json!({
                "provider": "copilot", "credential": "oauth", "token": token, "rev": rev,
                "rotates": false, "leaseBy": "x", "leaseUntil": NOW,
            }))
        };
        let (l, t) = resolve(&copilot("old", 1), &copilot("new", 2), "me", true, NOW);
        assert_eq!(l["token"], "new");
        assert!(!l.contains_key(LEASE_BY) && !t.contains_key(LEASE_UNTIL));
    }

    #[test]
    fn a_machine_using_the_account_live_takes_the_lease_from_a_parked_holder() {
        let mine = grok("t", 1, NOW, ("me", NOW + LEASE_TTL_S, true));
        let parked = grok("t", 1, NOW, ("other", NOW + 60, false));
        let (l, t) = resolve(&mine, &parked, "me", true, NOW);
        assert_eq!(lease_of(&l), ("me".into(), NOW + LEASE_TTL_S, true));
        assert_eq!(lease_of(&l), lease_of(&t));
        // Not live here: the other machine's live lease stays.
        let (l, _) = resolve(&mine, &parked, "me", false, NOW);
        assert_eq!(lease_of(&l), ("other".into(), NOW + 60, false));
    }

    #[test]
    fn two_machines_live_at_once_keep_the_first_lease() {
        let mine = grok("t", 1, NOW, ("me", NOW + LEASE_TTL_S, true));
        let live_there = grok("t", 1, NOW, ("other", NOW + 60, true));
        let (l, _) = resolve(&mine, &live_there, "me", true, NOW);
        assert_eq!(lease_of(&l), ("other".into(), NOW + 60, true));
        // Lapsed: taken.
        let (l, _) = resolve(
            &mine,
            &grok("t", 1, NOW, ("other", NOW, true)),
            "me",
            true,
            NOW,
        );
        assert_eq!(lease_of(&l).0, "me");
    }

    #[test]
    fn a_holder_that_parks_the_account_keeps_the_lease_but_not_the_live_mark() {
        let theirs = grok("t", 1, NOW, ("me", NOW + LEASE_TTL_S, true));
        let (l, _) = resolve(&theirs, &theirs, "me", false, NOW);
        assert_eq!(lease_of(&l), ("me".into(), NOW + LEASE_TTL_S, false));
    }
}
