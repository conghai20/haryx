//! The OS keyring as Codex's `keyring` crate uses it, behind the store's [`KeychainBackend`] trait so
//! tests swap in an in-memory one.
//!
//! - macOS: the login Keychain's generic passwords, through `security` ([`Security`]).
//! - Windows: Credential Manager generic credentials. The `keyring` crate names them
//!   `<account>.<service>` and stores the secret as UTF-16 little-endian, so HaryX does the same.
//! - Linux: the Secret Service, through `secret-tool`, with the attributes the `keyring` crate sets
//!   (`service`, `username`, `target=default`, `application=rust-keyring`).

use std::sync::Arc;

use crate::credentials::KeychainBackend;
#[cfg(not(target_os = "macos"))]
use crate::keychain::KeychainError;

/// The keyring this machine has.
pub fn system() -> Arc<dyn KeychainBackend> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(crate::keychain::Security::system())
    }
    #[cfg(windows)]
    {
        Arc::new(wincred::CredentialManager)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Arc::new(secret_tool::SecretTool)
    }
}

#[cfg(windows)]
mod wincred {
    use super::{KeychainBackend, KeychainError};
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
        CredWriteW,
    };

    pub struct CredentialManager;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The `keyring` crate's default target name.
    fn target(service: &str, account: &str) -> Vec<u16> {
        wide(&format!("{account}.{service}"))
    }

    fn last_error(what: &str) -> KeychainError {
        let code = unsafe { GetLastError() };
        KeychainError::Failed(format!("Credential Manager {what} failed (error {code})"))
    }

    impl KeychainBackend for CredentialManager {
        fn get_password(
            &self,
            service: &str,
            account: &str,
        ) -> Result<Option<String>, KeychainError> {
            let name = target(service, account);
            let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `name` is NUL-terminated and outlives the call; `cred` receives an allocation
            // that is freed with CredFree below.
            let ok = unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) };
            if ok == 0 {
                let code = unsafe { GetLastError() };
                if code == ERROR_NOT_FOUND {
                    return Ok(None);
                }
                return Err(KeychainError::Failed(format!(
                    "Credential Manager read failed (error {code})"
                )));
            }
            // SAFETY: CredReadW succeeded, so `cred` points at a valid CREDENTIALW whose blob holds
            // `CredentialBlobSize` bytes.
            let bytes = unsafe {
                let c = &*cred;
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            unsafe { CredFree(cred as *const _) };
            if bytes.len() % 2 != 0 {
                return Err(KeychainError::Failed(
                    "Credential Manager entry is not UTF-16".into(),
                ));
            }
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes(*p))
                .collect();
            String::from_utf16(&units)
                .map(Some)
                .map_err(|_| KeychainError::Failed("Credential Manager entry is not UTF-16".into()))
        }

        fn set_password(
            &self,
            service: &str,
            account: &str,
            password: &str,
        ) -> Result<(), KeychainError> {
            let mut name = target(service, account);
            let mut user = wide(account);
            let mut alias = wide("");
            let mut comment = wide("HaryX (keyring-compatible)");
            let mut blob: Vec<u8> = password
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .collect();
            let cred = CREDENTIALW {
                Flags: 0,
                Type: CRED_TYPE_GENERIC,
                TargetName: name.as_mut_ptr(),
                Comment: comment.as_mut_ptr(),
                LastWritten: FILETIME {
                    dwLowDateTime: 0,
                    dwHighDateTime: 0,
                },
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_ENTERPRISE,
                AttributeCount: 0,
                Attributes: std::ptr::null_mut(),
                TargetAlias: alias.as_mut_ptr(),
                UserName: user.as_mut_ptr(),
            };
            // SAFETY: every pointer in `cred` points into a buffer that outlives the call.
            let ok = unsafe { CredWriteW(&cred, 0) };
            blob.iter_mut().for_each(|b| *b = 0);
            if ok == 0 {
                return Err(last_error("write"));
            }
            Ok(())
        }

        fn delete_password(&self, service: &str, account: &str) -> Result<(), KeychainError> {
            let name = target(service, account);
            // SAFETY: `name` is NUL-terminated and outlives the call.
            let ok = unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if ok == 0 {
                let code = unsafe { GetLastError() };
                if code != ERROR_NOT_FOUND {
                    return Err(KeychainError::Failed(format!(
                        "Credential Manager delete failed (error {code})"
                    )));
                }
            }
            Ok(())
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod secret_tool {
    use std::time::Duration;

    use super::{KeychainBackend, KeychainError};
    use crate::spawn::{self, RunOptions};

    pub struct SecretTool;

    const TIMEOUT: Duration = Duration::from_secs(10);

    fn run(args: &[&str], input: Option<&str>) -> Result<spawn::RunOutput, KeychainError> {
        let mut argv = vec!["secret-tool"];
        argv.extend_from_slice(args);
        let opts = RunOptions {
            input: input.map(|s| s.as_bytes().to_vec()),
            timeout: Some(TIMEOUT),
            ..Default::default()
        };
        spawn::run(&argv, &opts)
            .map_err(|e| KeychainError::Failed(format!("secret-tool did not run: {e}")))
    }

    impl KeychainBackend for SecretTool {
        fn get_password(
            &self,
            service: &str,
            account: &str,
        ) -> Result<Option<String>, KeychainError> {
            let out = run(&["lookup", "service", service, "username", account], None)?;
            if out.success() {
                return Ok(Some(out.stdout.trim_end_matches('\n').to_owned()));
            }
            // secret-tool says nothing and exits 1 when no item matches.
            if out.stderr.trim().is_empty() {
                return Ok(None);
            }
            Err(KeychainError::Failed(format!(
                "secret-tool lookup: {}",
                out.stderr.trim()
            )))
        }

        fn set_password(
            &self,
            service: &str,
            account: &str,
            password: &str,
        ) -> Result<(), KeychainError> {
            let label = format!("Password for '{account}' on '{service}'");
            let args = [
                "store",
                "--label",
                &label,
                "service",
                service,
                "username",
                account,
                "target",
                "default",
                "application",
                "rust-keyring",
            ];
            let out = run(&args, Some(password))?;
            if out.success() {
                Ok(())
            } else {
                Err(KeychainError::Failed(format!(
                    "secret-tool store: {}",
                    out.stderr.trim()
                )))
            }
        }

        fn delete_password(&self, service: &str, account: &str) -> Result<(), KeychainError> {
            let out = run(&["clear", "service", service, "username", account], None)?;
            if out.success() || out.stderr.trim().is_empty() {
                Ok(())
            } else {
                Err(KeychainError::Failed(format!(
                    "secret-tool clear: {}",
                    out.stderr.trim()
                )))
            }
        }
    }
}
