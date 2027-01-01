//! Independent of the Microsoft token. Only a verified Bridge can be remembered.
use super::*;
use crate::{
    bridge::{Bridge, Config},
    connection::Account,
};

fn key() -> Vec<u16> {
    "PetrMail/ProtonBridge/primary/v1\0"
        .encode_utf16()
        .collect()
}

fn encode(id: u128, config: &Config, secret: &str) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let mut bytes = Zeroizing::new(Vec::new());
    bytes.extend(id.to_le_bytes());
    let mut metadata = config.clone();
    let cert = std::mem::take(&mut metadata.certificate);
    let json = serde_json::to_vec(&metadata).map_err(|_| Failure::Storage)?;
    for slice in [&json, &cert] {
        let n = u16::try_from(slice.len()).map_err(|_| Failure::Storage)?;
        bytes.extend(n.to_le_bytes());
        bytes.extend(slice);
    }
    bytes.extend(secret.as_bytes());
    if bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(Failure::Storage);
    }
    Ok(bytes)
}
fn decode(mut bytes: &[u8]) -> Result<(u128, Config, Zeroizing<String>), Failure> {
    fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], Failure> {
        let (data, rest) = input.split_at_checked(len).ok_or(Failure::Storage)?;
        *input = rest;
        Ok(data)
    }
    fn section<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], Failure> {
        let n = u16::from_le_bytes(take(input, 2)?.try_into().map_err(|_| Failure::Storage)?);
        take(input, n.into())
    }
    let id = u128::from_le_bytes(
        take(&mut bytes, 16)?
            .try_into()
            .map_err(|_| Failure::Storage)?,
    );
    let mut config: Config =
        serde_json::from_slice(section(&mut bytes)?).map_err(|_| Failure::Storage)?;
    config.certificate = section(&mut bytes)?.to_vec();
    let secret = std::str::from_utf8(bytes).map_err(|_| Failure::Storage)?;
    if secret.is_empty() {
        return Err(Failure::Storage);
    }
    Ok((id, config, Zeroizing::new(secret.to_owned())))
}

pub(crate) fn connect(bridge: Bridge, remember: bool) -> Result<Account, Failure> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| Failure::Storage)?;
    let id = u128::from_le_bytes(random);
    bridge.verify().map_err(Failure::Bridge)?;
    let blob = remember
        .then(|| encode(id, &bridge.config, &bridge.secret))
        .transpose()?;
    let account = Account::proton(bridge, format!("{id:032x}"))?;
    if let Some(blob) = blob {
        let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
        if read_blob(key(), decode)?.is_some() {
            return Err(Failure::Storage);
        }
        write_blob(key(), blob)?;
    }
    Ok(account)
}

pub(crate) fn restore() -> Result<Option<Account>, Failure> {
    let Some((id, config, secret)) = read_blob(key(), decode)? else {
        return Ok(None);
    };
    let bridge = Bridge::new(config, secret).map_err(Failure::Bridge)?;
    Account::proton(bridge, format!("{id:032x}")).map(Some)
}
pub(crate) fn forget(id: &str) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    if let Some((saved, _, _)) = read_blob(key(), decode)?
        && format!("proton-{saved:032x}") == id
    {
        delete_blob(key())?;
    }
    Ok(())
}

#[test]
fn roundtrip_and_fail_closed_on_truncation() {
    use crate::bridge::{Endpoint, Mode};
    let config = Config {
        username: "test@example.org".into(),
        certificate: vec![0, 255, 1],
        imap: Endpoint {
            mode: Mode::StartTls,
            port: 1143,
        },
        smtp: Endpoint {
            mode: Mode::Implicit,
            port: 1025,
        },
    };
    let bytes = encode(7, &config, "x").unwrap();
    let (id, copy, secret) = decode(&bytes).unwrap();
    assert_eq!(id, 7);
    assert_eq!(copy.certificate, config.certificate);
    assert_eq!(secret.as_str(), "x");
    for len in 0..bytes.len() {
        assert!(decode(&bytes[..len]).is_err())
    }
    assert!(encode(1, &config, &"x".repeat(2560)).is_err());
}
