//! Another tool's Keychain items, found by service (generic) or server (internet) alone.
//!
//! A tool HaryX switches (Copilot, Zed) files its sign-in under an account name HaryX does not
//! know beforehand (a user id, a login), so these calls first read the item's `acct` attribute
//! (no secret, so no prompt), then its password with `-w`. Writes go through `security -i` on
//! stdin with the value hex-encoded (`-X`), so a secret never appears in argv.

use super::{KeychainError, NOT_FOUND_RC, SECURITY_STDIN_LINE_LIMIT, Security, hex, quote};

/// Which class of Keychain item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemClass {
    /// `kSecClassGenericPassword`, named by service.
    Generic,
    /// `kSecClassInternetPassword`, named by server (Zed: `https://zed.dev`).
    Internet,
}

impl ItemClass {
    fn verb(self, op: &str) -> String {
        match self {
            ItemClass::Generic => format!("{op}-generic-password"),
            ItemClass::Internet => format!("{op}-internet-password"),
        }
    }
}

impl Security {
    /// The account of the first item of `class` named `name`, without reading its secret.
    pub fn find_item_account(
        &self,
        class: ItemClass,
        name: &str,
    ) -> Result<Option<String>, KeychainError> {
        let op = class.verb("find");
        let out = self.checked(&op, &[&op, "-s", name], None, self.timeout)?;
        match out.code {
            Some(0) => Ok(Some(parse_account(&out.stdout).unwrap_or_default())),
            Some(NOT_FOUND_RC) => Ok(None),
            _ => Err(Self::failure(&op, &out)),
        }
    }

    /// The password of the item of `class` named `name` with `account`, `None` when absent.
    pub fn get_item_password(
        &self,
        class: ItemClass,
        name: &str,
        account: &str,
    ) -> Result<Option<String>, KeychainError> {
        let op = class.verb("find");
        let out = self.checked(
            &op,
            &[&op, "-a", account, "-s", name, "-w"],
            None,
            self.timeout,
        )?;
        match out.code {
            Some(0) => Ok(Some(
                out.stdout
                    .strip_suffix('\n')
                    .unwrap_or(&out.stdout)
                    .to_string(),
            )),
            Some(NOT_FOUND_RC) => Ok(None),
            _ => Err(Self::failure(&op, &out)),
        }
    }

    /// Create or update (`-U`) an item of `class`, through stdin only.
    pub fn set_item_password(
        &self,
        class: ItemClass,
        name: &str,
        account: &str,
        password: &str,
    ) -> Result<(), KeychainError> {
        let op = class.verb("add");
        let command = format!(
            "{op} -U -a {} -s {} -X {}\n",
            quote(account),
            quote(name),
            hex(password.as_bytes())
        );
        if command.len() > SECURITY_STDIN_LINE_LIMIT {
            return Err(KeychainError::Failed(format!(
                "{op}: the value is too large to write without exposing it"
            )));
        }
        let out = self.checked(&op, &["-i"], Some(command), self.timeout)?;
        if out.success() {
            Ok(())
        } else {
            Err(Self::failure(&op, &out))
        }
    }

    /// Delete one item of `class`; already absent is success.
    pub fn delete_item_password(
        &self,
        class: ItemClass,
        name: &str,
        account: &str,
    ) -> Result<(), KeychainError> {
        let op = class.verb("delete");
        let out = self.checked(&op, &[&op, "-a", account, "-s", name], None, self.timeout)?;
        match out.code {
            Some(0) | Some(NOT_FOUND_RC) => Ok(()),
            _ => Err(Self::failure(&op, &out)),
        }
    }
}

/// The `acct` attribute in `security find-*-password`'s attribute listing: `"acct"<blob>="123"`,
/// `"acct"<blob>=0x3132 "12"` for a value with unprintable bytes, or `<NULL>`.
fn parse_account(listing: &str) -> Option<String> {
    let rest = listing
        .lines()
        .find_map(|l| l.trim().strip_prefix("\"acct\"<blob>="))?
        .trim();
    if rest == "<NULL>" {
        return Some(String::new());
    }
    if let Some(hex_part) = rest.strip_prefix("0x") {
        let digits = hex_part.split_whitespace().next().unwrap_or("");
        let bytes: Option<Vec<u8>> = (0..digits.len() / 2)
            .map(|i| u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok())
            .collect();
        return bytes.map(|b| String::from_utf8_lossy(&b).into_owned());
    }
    Some(rest.trim_matches('"').to_owned())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn fake(body: &str) -> (TempDir, Security) {
        let dir = TempDir::new().unwrap();
        let bin = dir.path().join("security");
        let log = dir.path().display().to_string();
        crate::test_exec::write_exec(
            &bin,
            &format!(
                "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{log}/argv.log'\n\
                 cat > '{log}/stdin.log'\n{body}\n"
            ),
        );
        let security = Security::with_binary(&bin);
        (dir, security)
    }

    fn read(dir: &TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    }

    #[test]
    fn the_account_is_read_from_the_attributes_without_the_secret() {
        let listing = "keychain: \"/x\"\nattributes:\n    \"acct\"<blob>=\"4242\"\n    \"srvr\"<blob>=\"https://zed.dev\"";
        let (dir, sec) = fake(&format!("printf '%s\\n' '{listing}'"));
        let account = sec
            .find_item_account(ItemClass::Internet, "https://zed.dev")
            .unwrap();
        assert_eq!(account.as_deref(), Some("4242"));
        let argv = read(&dir, "argv.log");
        assert_eq!(argv, "find-internet-password\n-s\nhttps://zed.dev\n");
    }

    #[test]
    fn a_missing_item_is_none_and_a_failure_is_an_error() {
        let (_dir, sec) = fake("exit 44");
        assert_eq!(
            sec.find_item_account(ItemClass::Generic, "s").unwrap(),
            None
        );
        assert_eq!(
            sec.get_item_password(ItemClass::Generic, "s", "a").unwrap(),
            None
        );
        sec.delete_item_password(ItemClass::Internet, "s", "a")
            .unwrap();
        let (_dir, sec) = fake("exit 36");
        assert!(sec.find_item_account(ItemClass::Generic, "s").is_err());
    }

    #[test]
    fn a_write_sends_the_value_hex_encoded_on_stdin_only() {
        let (dir, sec) = fake("exit 0");
        sec.set_item_password(ItemClass::Internet, "https://zed.dev", "42", "tok")
            .unwrap();
        assert_eq!(read(&dir, "argv.log"), "-i\n");
        let stdin = read(&dir, "stdin.log");
        assert!(stdin.starts_with("add-internet-password -U -a \"42\" -s \"https://zed.dev\""));
        assert!(stdin.contains("-X 746f6b"), "{stdin}");
        assert!(!stdin.contains("tok"));
    }

    #[test]
    fn accounts_parse_from_each_listing_form() {
        assert_eq!(parse_account("\"acct\"<blob>=<NULL>").as_deref(), Some(""));
        assert_eq!(
            parse_account("  \"acct\"<blob>=0x3132  \"12\"").as_deref(),
            Some("12")
        );
        assert_eq!(parse_account("\"svce\"<blob>=\"x\""), None);
    }
}
