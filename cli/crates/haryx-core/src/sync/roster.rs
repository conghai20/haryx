//! The accounts on this machine, of every tool, without a single token.
//!
//! Two uses: [`push`] publishes them as one `provider-account` row per machine, so HaryX web can
//! show every account and the machines that have it without opening a row that holds a token; and
//! [`super::removals`] finds the account a removal on another machine means. Older HaryX versions
//! ignore the row.

use jiff::Timestamp;
use log::debug;
use serde::Serialize;
use serde_json::{Value, json};

use super::crypto::SyncKey;
use super::merge::Values;
use super::remote::Row;
use super::state::State;
use super::{
    Context, KIND_ACCOUNT, KIND_CREDENTIAL, KIND_PROVIDER_ACCOUNT, KIND_PROVIDER_CREDENTIAL,
    Opened, SyncError, antigravity, codex, open, providers, sources, swap, write_row,
};

/// `provider` of the row that carries a machine's list.
const PROVIDER: &str = "roster";
const SCHEMA: u32 = 1;
pub const CLAUDE: &str = "claude";

/// One account on this machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The account's row on the server, the same on every machine.
    pub id: String,
    pub provider: &'static str,
    /// What tells it apart when it has no alias: an email, or the end of a key.
    pub name: String,
    pub email: Option<String>,
    pub organization_uuid: Option<String>,
    pub organization_name: Option<String>,
    pub alias: Option<String>,
    pub plan: Option<String>,
    pub credential: Option<&'static str>,
    pub signed_in: bool,
    #[serde(skip)]
    pub num: String,
    /// Every row this account may have: `id`, and for Claude the row of its token too.
    #[serde(skip)]
    pub rows: Vec<String>,
    /// Unix seconds; 0 when unknown.
    #[serde(skip)]
    pub added_at: i64,
}

/// The rows of a Claude account: its settings, and its key or token.
pub(super) fn claude_rows(key: &SyncKey, email: &str, org: &str) -> Vec<String> {
    [KIND_ACCOUNT, KIND_CREDENTIAL]
        .map(|kind| State::row_id(kind, &key.row_key(&sources::label(kind, email, org))))
        .to_vec()
}

/// Every account here that sync can name. An account that could not be read is named in `problems`.
pub(super) fn entries(
    ctx: &Context<'_>,
    key: &SyncKey,
    problems: &mut Vec<String>,
) -> Result<Vec<Entry>, SyncError> {
    let mut out = Vec::new();
    for a in sources::read_accounts(ctx.switcher)?.0 {
        let rows = claude_rows(key, &a.email, &a.organization_uuid);
        out.push(Entry {
            id: rows[0].clone(),
            provider: CLAUDE,
            name: a.email.clone(),
            alias: a
                .settings
                .get("alias")
                .and_then(Value::as_str)
                .map(str::to_owned),
            email: Some(a.email),
            organization_uuid: Some(a.organization_uuid),
            organization_name: Some(a.organization_name),
            plan: None,
            credential: None,
            signed_in: true,
            num: a.num,
            rows,
            added_at: a.added_at,
        });
    }

    let gemini = providers::gemini_store(ctx);
    match gemini.list() {
        Ok((accounts, _)) => {
            for a in accounts {
                let secret = match gemini.stored_key(&a) {
                    Ok(secret) => secret,
                    Err(e) => {
                        problems.push(format!("Gemini {}: {e}", a.display()));
                        continue;
                    }
                };
                let name = match (&a.vertex, &a.key_hint) {
                    (Some(v), _) => format!("Vertex {}", v.project),
                    (None, Some(hint)) => format!("API key …{hint}"),
                    (None, None) => "API key".to_owned(),
                };
                let row = key.row_key(&providers::identity(&a, &secret));
                out.push(Entry {
                    alias: a.alias.clone(),
                    credential: Some(a.credential.name()),
                    ..tool_entry(
                        "gemini",
                        KIND_PROVIDER_CREDENTIAL,
                        &row,
                        a.num,
                        a.added_at,
                        name,
                    )
                });
            }
        }
        Err(e) => problems.push(format!("Gemini accounts: {e}")),
    }

    match codex::codex_store(ctx).list() {
        Ok((accounts, _)) => out.extend(accounts.into_iter().map(|a| {
            let row = codex::row_key(key, &a.identity_key());
            Entry {
                email: a.email.clone(),
                alias: a.alias.clone(),
                plan: a.plan.clone(),
                credential: Some(a.credential.name()),
                signed_in: a.signed_in,
                ..tool_entry(
                    "codex",
                    KIND_PROVIDER_CREDENTIAL,
                    &row,
                    a.num,
                    a.added_at,
                    a.identity().label(),
                )
            }
        })),
        Err(e) => problems.push(format!("Codex accounts: {e}")),
    }

    for side in swap::swap_sides(ctx, problems) {
        let provider = side.store.provider();
        match side.store.list() {
            Ok((accounts, _)) => out.extend(accounts.into_iter().map(|a| {
                let row = swap::row_key(key, &side, &a.identity);
                let name = a
                    .email
                    .clone()
                    .or_else(|| a.key_hint.as_ref().map(|h| format!("API key …{h}")))
                    .unwrap_or_else(|| format!("{} account {}", provider.label(), a.num));
                Entry {
                    email: a.email.clone(),
                    alias: a.alias.clone(),
                    plan: a.plan.clone(),
                    credential: Some(swap::credential_name(a.credential)),
                    signed_in: a.signed_in,
                    ..tool_entry(
                        provider.name(),
                        KIND_PROVIDER_CREDENTIAL,
                        &row,
                        a.num,
                        a.added_at,
                        name,
                    )
                }
            })),
            Err(e) => problems.push(format!("{} accounts: {e}", provider.label())),
        }
    }

    let agy = antigravity::antigravity_store(ctx);
    match agy.list() {
        Ok(accounts) => {
            for a in accounts {
                // Signed out, or the email not known yet: nothing matches it across machines.
                let Some(email) = agy.email(&a).filter(|_| agy.signed_in(&a)) else {
                    continue;
                };
                let row = antigravity::row_key(key, &email);
                out.push(Entry {
                    email: Some(email.clone()),
                    alias: a.alias.clone(),
                    ..tool_entry(
                        "antigravity",
                        KIND_PROVIDER_ACCOUNT,
                        &row,
                        a.num,
                        a.added_at,
                        email,
                    )
                });
            }
        }
        Err(e) => problems.push(format!("Antigravity accounts: {e}")),
    }
    Ok(out)
}

fn tool_entry(
    provider: &'static str,
    kind: &str,
    row_key: &str,
    num: i64,
    added_at: i64,
    name: String,
) -> Entry {
    let id = State::row_id(kind, row_key);
    Entry {
        rows: vec![id.clone()],
        id,
        provider,
        name,
        email: None,
        organization_uuid: None,
        organization_name: None,
        alias: None,
        plan: None,
        credential: None,
        signed_in: true,
        num: num.to_string(),
        added_at,
    }
}

/// Whether an Antigravity profile here is signed out or does not show its email yet: it may be any
/// account, so [`entries`] leaves it out.
pub(super) fn has_unnamed_antigravity(ctx: &Context<'_>) -> bool {
    let agy = antigravity::antigravity_store(ctx);
    agy.list().map_or(true, |all| {
        all.iter()
            .any(|a| !agy.signed_in(a) || agy.email(a).is_none())
    })
}

/// Forget `entry` on this machine, as its own `remove` command does.
pub(super) fn remove(ctx: &Context<'_>, entry: &Entry) -> crate::Result<()> {
    let num = entry.num.as_str();
    match entry.provider {
        CLAUDE => ctx.switcher.forget_slot(num, &entry.name).map(drop),
        "gemini" => providers::gemini_store(ctx).remove(num).map(drop),
        "codex" => codex::codex_store(ctx).remove(num).map(drop),
        "antigravity" => antigravity::antigravity_store(ctx).remove(num).map(drop),
        other => {
            let sides = swap::swap_sides(ctx, &mut Vec::new());
            match sides.iter().find(|s| s.store.provider().name() == other) {
                Some(side) => side.store.remove(num).map(drop),
                None => Err(crate::Error::General(format!("no store for {other}"))),
            }
        }
    }
}

/// The label a machine's row key is derived from.
fn label(machine_id: &str) -> String {
    format!("roster:{machine_id}")
}

/// Write this machine's list when it changed. Best effort: it never fails a sync.
pub(super) fn push(ctx: &Context<'_>, key: &SyncKey, rows: &[Row]) {
    if let Err(err) = push_inner(ctx, key, rows) {
        debug!("account list not published: {err}");
    }
}

fn push_inner(ctx: &Context<'_>, key: &SyncKey, rows: &[Row]) -> Result<(), SyncError> {
    let mut problems = Vec::new();
    let accounts = entries(ctx, key, &mut problems)?;
    if !problems.is_empty() {
        // Not "that account is gone": keep the last full list.
        return Err(SyncError::Local(problems.join("; ")));
    }
    let machine = crate::machine::machine_id(ctx.root);
    let row_key = key.row_key(&label(&machine));
    let accounts = json!(accounts);
    let current = rows
        .iter()
        .find(|r| r.kind == KIND_PROVIDER_ACCOUNT && r.key == row_key);
    if let Some(row) = current
        && let Opened::Doc(doc) = open(key, row)
        && doc.values.get("accounts") == Some(&accounts)
    {
        return Ok(());
    }
    let updated_at = Timestamp::from_second(ctx.now)
        .unwrap_or_default()
        .to_string();
    let values: Values = [
        ("provider", json!(PROVIDER)),
        ("schema", json!(SCHEMA)),
        ("machineId", json!(machine)),
        ("updatedAt", json!(updated_at)),
        ("accounts", accounts),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let version = current.map(|r| r.version);
    write_row(
        ctx,
        key,
        KIND_PROVIDER_ACCOUNT,
        &row_key,
        values,
        ctx.now,
        version,
    )
    .map(drop)
}
