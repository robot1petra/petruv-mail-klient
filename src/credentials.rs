//! A single generic credential, local to this Windows user and computer.
use crate::connection::{Failure, valid_address, valid_delivery_address};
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

type Record = (String, Option<String>, Zeroizing<String>);
fn decode(blob: &[u8]) -> Result<Record, Failure> {
    let (address, fields) = std::str::from_utf8(blob)
        .ok()
        .and_then(|s| s.split_once('\n'))
        .filter(|(a, _)| valid_address(a))
        .ok_or(Failure::Storage)?;
    let (id, refresh) = match fields.split_once('\n') {
        Some((tag, token)) => {
            let id = tag.strip_prefix("v2:").ok_or(Failure::Storage)?;
            crate::graph::validate_id(id).map_err(|_| Failure::Storage)?;
            (Some(id.to_owned()), token)
        }
        None if valid_delivery_address(address) && !fields.starts_with("v2:") => (None, fields),
        _ => return Err(Failure::Storage),
    };
    if refresh.is_empty() || refresh.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Failure::Storage);
    }
    Ok((address.to_owned(), id, Zeroizing::new(refresh.to_owned())))
}

// The delivery form needs only the validated address, never the saved grant.
pub fn saved_address(options: Options) -> Option<String> {
    if !options.delivery || options.offline_test || options.fixture.is_some() {
        return None;
    }
    read_record(options, |bytes| {
        let address = std::str::from_utf8(bytes.split(|c| *c == b'\n').next().unwrap_or_default())
            .map_err(|_| Failure::Storage)?;
        valid_delivery_address(address)
            .then(|| address.to_owned())
            .ok_or(Failure::Storage)
    })
    .ok()
    .flatten()
}

pub fn load(options: Options) -> Result<Option<Record>, Failure> {
    read_record(options, decode)
}
fn read_record<T>(
    options: Options,
    parse: impl FnOnce(&[u8]) -> Result<T, Failure>,
) -> Result<Option<T>, Failure> {
    read_blob(target(options)?, parse)
}
fn read_blob<T>(
    key: Vec<u16>,
    parse: impl FnOnce(&[u8]) -> Result<T, Failure>,
) -> Result<Option<T>, Failure> {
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

pub fn save(options: Options, address: &str, id: &str, refresh: &str) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    write_record(options, address, id, refresh)
}
pub fn rotate(
    options: Options,
    address: &str,
    id: &str,
    previous: &str,
    next: Option<&str>,
) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    let legacy = check_rotation(load(options)?, address, id, previous)?;
    if next.is_some() || legacy {
        write_record(options, address, id, next.unwrap_or(previous))?;
    }
    Ok(())
}
fn check_rotation(
    record: Option<Record>,
    address: &str,
    id: &str,
    previous: &str,
) -> Result<bool, Failure> {
    let (owner, pinned, saved) = record.ok_or(Failure::Storage)?;
    if !owner.eq_ignore_ascii_case(address)
        || pinned.as_deref().is_some_and(|p| p != id)
        || saved.as_str() != previous
    {
        return Err(Failure::Storage);
    }
    Ok(pinned.is_none())
}
#[test]
fn rotation_cannot_recreate_forgotten_or_replaced_record() {
    let record = || {
        Some((
            "test@outlook.com".into(),
            Some("id".into()),
            Zeroizing::new("old".into()),
        ))
    };
    assert!(check_rotation(None, "test@outlook.com", "id", "old").is_err());
    assert!(check_rotation(record(), "other@outlook.com", "id", "old").is_err());
    assert!(check_rotation(record(), "test@outlook.com", "id", "different").is_err());
    assert!(check_rotation(record(), "test@outlook.com", "other", "old").is_err());
    assert_eq!(
        check_rotation(record(), "Test@outlook.com", "id", "old"),
        Ok(false)
    );
    assert_eq!(
        check_rotation(
            decode(b"test@outlook.com\nold").ok(),
            "test@outlook.com",
            "id",
            "old"
        ),
        Ok(true)
    );
}
fn encode(address: &str, id: &str, refresh: &str) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let bytes = Zeroizing::new(format!("{address}\nv2:{id}\n{refresh}").into_bytes());
    if bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(Failure::Storage);
    }
    decode(&bytes)?;
    Ok(bytes)
}
fn write_record(options: Options, address: &str, id: &str, refresh: &str) -> Result<(), Failure> {
    write_blob(target(options)?, encode(address, id, refresh)?)
}
fn write_blob(mut key: Vec<u16>, mut bytes: Zeroizing<Vec<u8>>) -> Result<(), Failure> {
    if bytes.is_empty() || bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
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
    delete_blob(target(options)?)?;
    if !options.offline_test {
        crate::verdict::forget(crate::verdict::Provider::Microsoft).ok_or(Failure::Storage)?;
    }
    Ok(())
}
fn delete_blob(key: Vec<u16>) -> Result<(), Failure> {
    // SAFETY: key lives until CredDeleteW returns and contains a final NUL.
    unsafe {
        if CredDeleteW(key.as_ptr(), CRED_TYPE_GENERIC, 0) == 0 && GetLastError() != ERROR_NOT_FOUND
        {
            return Err(Failure::Storage);
        }
    }
    Ok(())
}

pub(crate) mod proton;
#[test]
fn validate_saved_record_without_accessing_the_windows_vault() {
    assert!(decode(b"sample@outlook.com\nfixture").is_ok());
    assert!(decode(b"sample@example.test\nfixture").is_err());
    assert!(decode(b"sample@example.test\nv2:abc\nfixture").is_ok());
    assert!(decode(b"sample@example.test\nv2:\nfixture").is_err());
    assert!(decode(b"sample@outlook.com\nv2:abc").is_err());
    assert!(encode("sample@example.test", "abc", &"x".repeat(2560)).is_err());
    assert!(decode(b"sample@outlook.com\n").is_err());
    assert!(decode(b"sample@outlook.com\nfixture\nextra").is_err());
    assert!(decode(&[0xff]).is_err());
}
