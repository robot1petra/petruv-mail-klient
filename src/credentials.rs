//! A single generic credential, local to this Windows user and computer.
use crate::connection::{Failure, valid_address};
use crate::options::Options;
use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::*;
use zeroize::{Zeroize, Zeroizing};

// Keep compare-and-replace atomic with respect to sign-out in this process.
// Never hold this lock while contacting Microsoft.
static CHANGES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn target(options: Options) -> Result<Vec<u16>, Failure> {
    let name = match (options.offline_test, options.session_test, options.fixture) {
        (true, Some(id), None) => format!("PetrMail.Test/{id:032x}\0"),
        (false, None, None) => format!("PetrMail/{}/v1\0", crate::connection::CLIENT_ID),
        _ => return Err(Failure::Storage),
    };
    Ok(name.encode_utf16().collect())
}

fn decode(blob: &[u8]) -> Result<(String, Zeroizing<String>), Failure> {
    let (address, refresh) = std::str::from_utf8(blob)
        .ok()
        .and_then(|s| s.split_once('\n'))
        .filter(|(a, r)| valid_address(a) && !r.is_empty() && !r.contains(char::is_whitespace))
        .ok_or(Failure::Storage)?;
    Ok((address.to_owned(), Zeroizing::new(refresh.to_owned())))
}

// The delivery form needs only the validated address, never the saved grant.
pub fn saved_address(options: Options) -> Option<String> {
    if !options.delivery || options.offline_test || options.fixture.is_some() {
        return None;
    }
    read_record(options, |bytes| {
        let address = std::str::from_utf8(bytes.split(|c| *c == b'\n').next().unwrap_or_default())
            .map_err(|_| Failure::Storage)?;
        valid_address(address)
            .then(|| address.to_owned())
            .ok_or(Failure::Storage)
    })
    .ok()
    .flatten()
}

pub fn load(options: Options) -> Result<Option<(String, Zeroizing<String>)>, Failure> {
    read_record(options, decode)
}
fn read_record<T>(
    options: Options,
    parse: impl FnOnce(&[u8]) -> Result<T, Failure>,
) -> Result<Option<T>, Failure> {
    let key = target(options)?;
    let mut raw = ptr::null_mut();
    // SAFETY: key is NUL terminated, raw is an output pointer. Only read the
    // returned allocation on success and release it exactly once with CredFree.
    unsafe {
        if CredReadW(key.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) == 0 {
            return if GetLastError() == ERROR_NOT_FOUND {
                Ok(None)
            } else {
                Err(Failure::Storage)
            };
        }
        let cred = &*raw;
        let result = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            Err(Failure::Storage)
        } else {
            let bytes = std::slice::from_raw_parts_mut(
                cred.CredentialBlob,
                cred.CredentialBlobSize as usize,
            );
            let value = parse(bytes);
            bytes.zeroize();
            value.map(Some)
        };
        CredFree(raw.cast());
        result
    }
}

pub fn save(options: Options, address: &str, refresh: &str) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    write_record(options, address, refresh)
}
pub fn rotate(
    options: Options,
    address: &str,
    previous: &str,
    next: Option<&str>,
) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    check_rotation(load(options)?, address, previous)?;
    if let Some(value) = next {
        write_record(options, address, value)?;
    }
    Ok(())
}
fn check_rotation(
    record: Option<(String, Zeroizing<String>)>,
    address: &str,
    previous: &str,
) -> Result<(), Failure> {
    let (owner, saved) = record.ok_or(Failure::Storage)?;
    if !owner.eq_ignore_ascii_case(address) || saved.as_str() != previous {
        return Err(Failure::Storage);
    }
    Ok(())
}
#[test]
fn rotation_cannot_recreate_forgotten_or_replaced_record() {
    let record = || Some(("test@outlook.com".into(), Zeroizing::new("old".into())));
    assert!(check_rotation(None, "test@outlook.com", "old").is_err());
    assert!(check_rotation(record(), "other@outlook.com", "old").is_err());
    assert!(check_rotation(record(), "test@outlook.com", "different").is_err());
    assert!(check_rotation(record(), "Test@outlook.com", "old").is_ok());
}
fn write_record(options: Options, address: &str, refresh: &str) -> Result<(), Failure> {
    let mut key = target(options)?;
    let mut bytes = Zeroizing::new(format!("{address}\n{refresh}").into_bytes());
    if bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(Failure::Storage);
    }
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: key.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        CredentialBlob: bytes.as_mut_ptr(),
        CredentialBlobSize: bytes.len() as u32,
        ..Default::default()
    };
    // SAFETY: key and bytes stay alive throughout this synchronous copy.
    if unsafe { CredWriteW(&cred, 0) } == 0 {
        return Err(Failure::Storage);
    }
    Ok(())
}

pub fn forget(options: Options) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    let key = target(options)?;
    // SAFETY: key lives until CredDeleteW returns and contains a final NUL.
    unsafe {
        if CredDeleteW(key.as_ptr(), CRED_TYPE_GENERIC, 0) == 0 && GetLastError() != ERROR_NOT_FOUND
        {
            return Err(Failure::Storage);
        }
    }
    Ok(())
}

#[test]
fn validate_saved_record_without_accessing_the_windows_vault() {
    assert!(decode(b"sample@outlook.com\nfixture").is_ok());
    assert!(decode(b"sample@example.test\nfixture").is_err());
    assert!(decode(b"sample@outlook.com\n").is_err());
    assert!(decode(b"sample@outlook.com\nfixture\nextra").is_err());
    assert!(decode(&[0xff]).is_err());
}
