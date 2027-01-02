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

fn remembered(account: Account, id: u128) -> Account {
    account.with_verdicts(|| {
        read_blob(key(), |blob| Ok(blob.starts_with(&id.to_le_bytes()))) == Ok(Some(true))
    })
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
        return Ok(remembered(account, id));
    }
    Ok(account)
}

// Only public connection settings cross the UI boundary.
#[derive(Clone)]
pub struct Saved {
    id: u128,
    pub(crate) profile: Box<crate::bridge::Profile>,
    pub(crate) username: String,
    pub(crate) aliases: Vec<String>,
    pub(crate) imap: crate::bridge::Endpoint,
    pub(crate) smtp: crate::bridge::Endpoint,
}

impl Saved {
    pub(crate) fn new(id: u128, config: &Config) -> Self {
        Self {
            id,
            profile: Box::new(config.profile.clone()),
            username: config.username.clone(),
            aliases: config.aliases.clone(),
            imap: config.imap,
            smtp: config.smtp,
        }
    }

    fn matches(&self, id: u128, config: &Config) -> bool {
        self.id == id
            && *self.profile == config.profile
            && self.username == config.username
            && self.aliases == config.aliases
            && self.imap.port == config.imap.port
            && self.imap.mode == config.imap.mode
            && self.smtp.port == config.smtp.port
            && self.smtp.mode == config.smtp.mode
    }

    pub(crate) fn repair(
        self,
        imap: crate::bridge::Endpoint,
        smtp: crate::bridge::Endpoint,
        aliases: Vec<String>,
        profile: crate::bridge::Profile,
        replacement: Option<(Vec<u8>, Zeroizing<String>)>,
    ) -> Result<Account, Failure> {
        let (id, mut config, mut secret) = read_blob(key(), decode)?.ok_or(Failure::Storage)?;
        if !self.matches(id, &config) {
            return Err(Failure::Storage);
        }
        let original = encode(id, &config, &secret)?;
        config.imap = imap;
        config.smtp = smtp;
        config.aliases = aliases;
        config.profile = profile;
        // Never send a saved password under a different certificate pin.
        if let Some((certificate, password)) = replacement {
            config.certificate = certificate;
            secret = password;
        }
        let bridge = Bridge::new(config, secret).map_err(Failure::Bridge)?;
        bridge.verify().map_err(Failure::Bridge)?;
        let updated = encode(id, &bridge.config, &bridge.secret)?;
        let account = Account::proton(bridge, format!("{id:032x}"))?;
        let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
        let current = read_blob(key(), |data| Ok(data == original.as_slice()))?;
        if current != Some(true) {
            return Err(Failure::Storage);
        }
        write_blob(key(), updated)?;
        Ok(remembered(account, id))
    }
}

pub(crate) type Restoration = Result<Option<Account>, (Failure, Option<Saved>)>;

pub(crate) fn restore() -> Restoration {
    let Some((id, config, secret)) = read_blob(key(), decode).map_err(|e| (e, None))? else {
        return Ok(None);
    };
    let saved = Saved::new(id, &config);
    Bridge::new(config, secret)
        .map_err(Failure::Bridge)
        .and_then(|bridge| Account::proton(bridge, format!("{id:032x}")))
        .map(|account| Some(remembered(account, id)))
        .map_err(|e| (e, Some(saved)))
}
pub(crate) fn forget(id: &str) -> Result<(), Failure> {
    let _guard = CHANGES.lock().map_err(|_| Failure::Storage)?;
    if let Some((saved, _, _)) = read_blob(key(), decode)?
        && format!("proton-{saved:032x}") == id
    {
        delete_blob(key())?;
        crate::verdict::forget(crate::verdict::Provider::Proton).ok_or(Failure::Storage)?;
    }
    Ok(())
}

#[test]
fn roundtrip_and_fail_closed_on_truncation() {
    use crate::bridge::{Endpoint, Mode};
    let config = Config {
        profile: crate::bridge::Profile {
            name: "Tým".into(),
            personal: true,
            accent: crate::bridge::Accent::Teal,
        },
        username: "test@example.org".into(),
        aliases: vec!["alias@work.example".into()],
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
    let saved = Saved::new(7, &config);
    assert!(saved.matches(7, &config));
    assert!(!saved.matches(8, &config));
    let mut changed = config.clone();
    changed.smtp.port += 1;
    assert!(!saved.matches(7, &changed));
    changed = config.clone();
    changed.username = "other@example.org".into();
    assert!(!saved.matches(7, &changed));
    let bytes = encode(7, &config, "x").unwrap();
    let (id, copy, secret) = decode(&bytes).unwrap();
    assert_eq!(id, 7);
    assert_eq!(copy.certificate, config.certificate);
    assert_eq!(copy.aliases, config.aliases);
    let mut legacy = config.clone();
    assert!(config.profile == copy.profile);
    legacy.profile = Default::default();
    assert!(!saved.matches(7, &legacy));
    legacy.aliases.clear();
    let legacy_bytes = encode(7, &legacy, "x").unwrap();
    assert!(
        !legacy_bytes
            .windows(7)
            .any(|w| w == b"aliases" || w == b"profile")
    );
    assert!(decode(&legacy_bytes).unwrap().1.profile == Default::default());
    assert!(decode(&legacy_bytes).unwrap().1.aliases.is_empty());
    assert_eq!(secret.as_str(), "x");
    for len in 0..bytes.len() {
        assert!(decode(&bytes[..len]).is_err())
    }
    assert!(encode(1, &config, &"x".repeat(2560)).is_err());
}
