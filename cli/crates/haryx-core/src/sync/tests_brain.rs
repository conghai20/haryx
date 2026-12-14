//! The second brain's pasted tokens between two machines through the in-memory server.

use super::brain::token_stores;
use super::remote::Remote;
use super::tests::{Machine, World};
use crate::brain::auth::TokenStore;
use crate::switcher::test_support::sample;

const TOKEN: &str = "github_pat_11SECRET0123456789abcdef";

fn store(w: &World, m: &Machine) -> TokenStore {
    token_stores(&m.ctx(&w.server, &w.objects)).remove(0)
}

#[test]
fn the_connection_tokens_reach_the_other_machine_too() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    let stores = |m: &Machine| token_stores(&m.ctx(&w.server, &w.objects));
    stores(&a)[1].set("ntn_SECRET0123456789abcdef").unwrap();
    stores(&a)[2].set("sk-SECRET0123456789abcdef").unwrap();
    w.sync(&a);
    for r in w.server.list().unwrap() {
        assert!(
            !r.body.contains("SECRET") && !r.body.contains("notion"),
            "{}",
            r.kind
        );
    }
    w.sync(&b);
    let on_b = stores(&b);
    assert_eq!(on_b[0].get(), None, "the GitHub token stays apart");
    assert_eq!(on_b[1].get().as_deref(), Some("ntn_SECRET0123456789abcdef"));
    assert_eq!(on_b[2].get().as_deref(), Some("sk-SECRET0123456789abcdef"));
}

#[test]
fn a_pasted_token_reaches_the_other_machine_encrypted_and_a_removal_stays_local() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    store(&w, &a).set(TOKEN).unwrap();
    w.sync(&a);
    for r in w.server.list().unwrap() {
        assert!(
            !r.body.contains("SECRET") && !r.body.contains("brain"),
            "{}",
            r.kind
        );
    }
    w.sync(&b);
    assert_eq!(store(&w, &b).get().as_deref(), Some(TOKEN));

    // Removed on B after it synced: B stays without it, A keeps its own.
    store(&w, &b).clear();
    w.sync(&b);
    assert_eq!(store(&w, &b).get(), None);
    w.sync(&a);
    assert_eq!(store(&w, &a).get().as_deref(), Some(TOKEN));
}
