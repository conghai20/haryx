//! Windows: Credential Manager generic credentials by target name. The account is the
//! credential's `UserName`. `Ok(None)` from each function means "not this OS".

use super::{Blob, KeychainEntry};
#[cfg(not(windows))]
use crate::error::Result;

/// The text of a credential blob.
#[cfg_attr(not(windows), allow(dead_code))]
fn decode(bytes: &[u8], blob: Blob) -> Option<String> {
    match blob {
        Blob::Utf8 => String::from_utf8(bytes.to_vec()).ok(),
        Blob::Utf16 => {
            let (pairs, rest) = bytes.as_chunks::<2>();
            if !rest.is_empty() {
                return None;
            }
            let units: Vec<u16> = pairs.iter().map(|p| u16::from_le_bytes(*p)).collect();
            String::from_utf16(&units).ok()
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn encode(text: &str, blob: Blob) -> Vec<u8> {
    match blob {
        Blob::Utf8 => text.as_bytes().to_vec(),
        Blob::Utf16 => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    use super::{Blob, KeychainEntry, decode, encode};
    use crate::error::{Error, Result};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn failed(what: &str) -> Error {
        // SAFETY: reads this thread's last-error value; no pointers involved.
        let code = unsafe { GetLastError() };
        Error::Credential(format!("Credential Manager {what} failed (error {code})"))
    }

    /// Read a NUL-terminated UTF-16 string.
    ///
    /// SAFETY: `ptr` is null or points at a NUL-terminated UTF-16 string.
    unsafe fn from_wide(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        // SAFETY: the caller guarantees a NUL terminator, so every read is in bounds.
        unsafe {
            let len = (0..).take_while(|&i| *ptr.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
        }
    }

    pub fn find(target: &str, blob: Blob) -> Result<Option<Option<KeychainEntry>>> {
        let name = wide(target);
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `name` is NUL-terminated and outlives the call; `cred` is freed below.
        if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) } == 0 {
            // SAFETY: reads this thread's last-error value.
            if unsafe { GetLastError() } == ERROR_NOT_FOUND {
                return Ok(Some(None));
            }
            return Err(failed("read"));
        }
        // SAFETY: CredReadW succeeded, so `cred` is a valid CREDENTIALW with a blob of
        // `CredentialBlobSize` bytes and a NUL-terminated (or null) user name.
        let (bytes, account) = unsafe {
            let c = &*cred;
            let bytes = if c.CredentialBlob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            (bytes, from_wide(c.UserName))
        };
        // SAFETY: `cred` came from CredReadW and is freed once.
        unsafe { CredFree(cred as *const _) };
        let password = decode(&bytes, blob)
            .ok_or_else(|| Error::Credential("Credential Manager entry is not text".into()))?;
        Ok(Some(Some(KeychainEntry { account, password })))
    }

    pub fn store(target: &str, blob: Blob, entry: &KeychainEntry) -> Result<Option<()>> {
        let mut name = wide(target);
        let mut user = wide(&entry.account);
        let mut bytes = encode(&entry.password, blob);
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        // SAFETY: every pointer in `cred` points into a buffer that outlives the call.
        let ok = unsafe { CredWriteW(&cred, 0) };
        bytes.iter_mut().for_each(|b| *b = 0);
        if ok == 0 {
            return Err(failed("write"));
        }
        Ok(Some(()))
    }

    pub fn delete(target: &str) -> Result<Option<()>> {
        let name = wide(target);
        // SAFETY: `name` is NUL-terminated and outlives the call.
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            // SAFETY: reads this thread's last-error value.
            if unsafe { GetLastError() } != ERROR_NOT_FOUND {
                return Err(failed("delete"));
            }
        }
        Ok(Some(()))
    }
}

#[cfg(windows)]
pub(super) use imp::{delete, find, store};

#[cfg(not(windows))]
pub(super) fn find(_target: &str, _blob: Blob) -> Result<Option<Option<KeychainEntry>>> {
    Ok(None)
}

#[cfg(not(windows))]
pub(super) fn store(_target: &str, _blob: Blob, _entry: &KeychainEntry) -> Result<Option<()>> {
    Ok(None)
}

#[cfg(not(windows))]
pub(super) fn delete(_target: &str) -> Result<Option<()>> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blobs_round_trip_in_both_encodings() {
        for blob in [Blob::Utf8, Blob::Utf16] {
            assert_eq!(decode(&encode("tök", blob), blob).as_deref(), Some("tök"));
        }
        assert_eq!(decode(&[1, 2, 3], Blob::Utf16), None);
    }
}
