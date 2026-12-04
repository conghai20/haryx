//! `haryx ai desktop`: the command side of [`haryx_core::desktop`].

use haryx_core::Error;
use haryx_core::desktop::{self, AccountFolder};
use haryx_core::printer::dimmed;
use haryx_core::switcher::Switcher;
use serde_json::{Value, json};

use super::accounts::fail;
use super::profile_view::print_json;
use super::{CommandError, guard};
use crate::cli::DesktopAction;

pub fn run(action: &DesktopAction, debug: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    let switcher = Switcher::from_process(debug).map_err(fail)?;
    let roster = switcher
        .get_sequence_data_migrated()
        .map_err(fail)?
        .unwrap_or_default();
    let rows = desktop::account_folders(switcher.backup_dir(), &roster);
    match action {
        DesktopAction::Status { json } => {
            status(&rows, *json);
            Ok(())
        }
        DesktopAction::Path { account } => {
            let row = account_row(&switcher, &rows, account)?;
            path(row)
        }
        DesktopAction::Open { account, relaunch } => {
            let row = account_row(&switcher, &rows, account)?;
            open(row, *relaunch)
        }
    }
}

/// Each row's running Desktop PIDs; `None` when they cannot be read or this system has no Desktop.
#[cfg(any(target_os = "macos", windows))]
fn running_ids(rows: &[AccountFolder]) -> Option<Vec<Vec<u32>>> {
    let folders: Vec<_> = rows.iter().map(|r| r.folder.as_deref()).collect();
    super::desktop_open::process_ids(&folders)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn running_ids(_rows: &[AccountFolder]) -> Option<Vec<Vec<u32>>> {
    None
}

#[cfg(any(target_os = "macos", windows))]
fn open(row: &AccountFolder, relaunch: bool) -> Result<(), CommandError> {
    super::desktop_open::open(row, relaunch)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn open(_row: &AccountFolder, _relaunch: bool) -> Result<(), CommandError> {
    Err(fail(Error::General(
        "Opening Claude Desktop per account works on macOS and Windows only: there is no Claude \
         Desktop for this system"
            .into(),
    )))
}

fn row_json(row: &AccountFolder) -> Value {
    json!({
        "number": row.number,
        "email": row.email,
        "alias": row.alias,
        "uuid": row.uuid,
        "folder": row.folder.as_ref().map(|f| f.display().to_string()),
        "folderExists": row.exists,
        "signedInUuid": row.signed_in_uuid,
        "mismatch": row.is_mismatch(),
    })
}

/// One word for a folder's state in the text listing.
fn state(row: &AccountFolder) -> String {
    if row.folder.is_none() {
        "no account UUID".into()
    } else if !row.exists {
        "no folder".into()
    } else if row.is_mismatch() {
        format!(
            "signed in as another account ({})",
            row.signed_in_uuid.as_deref().unwrap_or_default()
        )
    } else if row.is_signed_in() {
        "signed in".into()
    } else {
        "not signed in yet".into()
    }
}

fn status(rows: &[AccountFolder], json: bool) {
    if json {
        let pids = running_ids(rows);
        let accounts: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut value = row_json(row);
                value["processIds"] = json!(pids.as_ref().map(|all| &all[i]));
                value
            })
            .collect();
        print_json(&json!({ "accounts": accounts }));
        return;
    }
    if rows.is_empty() {
        println!("No accounts.");
        return;
    }
    for row in rows {
        println!("{:>3}  {:<32}  {}", row.number, row.email, state(row));
        if let Some(folder) = row.folder.as_ref().filter(|_| row.exists) {
            println!("     {}", dimmed(&folder.display().to_string()));
        }
    }
}

fn account_row<'a>(
    switcher: &Switcher,
    rows: &'a [AccountFolder],
    account: &str,
) -> Result<&'a AccountFolder, CommandError> {
    let (num, _, _) = switcher.resolve_account(account).map_err(fail)?;
    rows.iter()
        .find(|r| r.number.to_string() == num)
        .ok_or_else(|| {
            fail(Error::AccountNotFound(format!(
                "Account-{num} does not exist"
            )))
        })
}

fn path(row: &AccountFolder) -> Result<(), CommandError> {
    let folder = row.folder.as_ref().ok_or_else(|| {
        fail(Error::General(format!(
            "{} has no account UUID, so it has no Claude Desktop folder",
            row.email
        )))
    })?;
    println!("{}", folder.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn row(folder: Option<&str>, exists: bool, signed_in: Option<&str>) -> AccountFolder {
        AccountFolder {
            number: 1,
            email: "a@x.com".into(),
            alias: String::new(),
            uuid: "a".into(),
            folder: folder.map(PathBuf::from),
            exists,
            signed_in_uuid: signed_in.map(str::to_owned),
        }
    }

    #[test]
    fn state_words() {
        assert_eq!(state(&row(None, false, None)), "no account UUID");
        assert_eq!(state(&row(Some("/f"), false, None)), "no folder");
        assert_eq!(state(&row(Some("/f"), true, None)), "not signed in yet");
        assert_eq!(state(&row(Some("/f"), true, Some("a"))), "signed in");
        assert_eq!(
            state(&row(Some("/f"), true, Some("b"))),
            "signed in as another account (b)"
        );
    }

    #[test]
    fn json_row_shape() {
        let v = row_json(&row(Some("/f"), true, Some("b")));
        assert_eq!(v["folder"], "/f");
        assert_eq!(v["folderExists"], true);
        assert_eq!(v["signedInUuid"], "b");
        assert_eq!(v["mismatch"], true);
        assert_eq!(row_json(&row(None, false, None))["folder"], Value::Null);
    }
}
