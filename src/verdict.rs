//! A0 verdicts only. No subject, body, raw identifier, or grant is persisted.
use crate::{private_cache, ui::minilm::Row};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Security::Cryptography::*,
    System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy)]
#[repr(i64)]
pub(crate) enum Provider {
    Microsoft = 1,
    Proton = 2,
}

const VARIANT: &[u8] = b"MiniLM-A0";
const VERSION: &str = "MiniLM-L12-v2-INT8/references-v1/A0";
type Key = [u8; 32];

fn digest(fields: &[&[u8]]) -> Key {
    let mut hash = Sha256::new();
    for field in fields {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field);
    }
    hash.finalize().into()
}

// DPAPI user scope. The entropy ties each sealed value to its purpose and owner.
fn protect(bytes: &[u8], entropy: &Key, seal: bool) -> Option<Zeroizing<Vec<u8>>> {
    if bytes.is_empty() || bytes.len() > 4096 {
        return None;
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let salt = CRYPT_INTEGER_BLOB {
        cbData: 32,
        pbData: entropy.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: both inputs are borrowed for the synchronous call. The API
    // allocates output on success and the caller releases it with LocalFree.
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                &salt,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &salt,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(slice.to_vec());
        slice.zeroize();
        LocalFree(output.pbData.cast());
        Some(result)
    }
}

fn database(parent: &Path) -> Option<Connection> {
    let path = private_cache::prepare(parent)?;
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?;
    db.busy_timeout(Duration::from_millis(250)).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF;
        PRAGMA temp_store=MEMORY;
        PRAGMA secure_delete=ON;
        PRAGMA journal_mode=DELETE;
        PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS owners(provider INTEGER PRIMARY KEY, sealed BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS checks(provider INTEGER NOT NULL REFERENCES owners ON DELETE CASCADE,
            tag BLOB NOT NULL, payload BLOB NOT NULL, UNIQUE(provider,tag));").ok()?;
    Some(db)
}

// Thread-affine: HANDLE is a raw pointer, so this guard cannot be sent to a
// different thread. No file or SQLite transaction stays open during inference.
pub(crate) struct MessageLock {
    handle: HANDLE,
    pub(crate) waited: bool,
}

impl Drop for MessageLock {
    fn drop(&mut self) {
        // SAFETY: constructed only after successful acquisition on this thread.
        unsafe {
            ReleaseMutex(self.handle);
            CloseHandle(self.handle);
        }
    }
}

pub(crate) struct Store {
    #[cfg(test)]
    pub(crate) on_wait: Option<Box<dyn Fn() + Send + Sync>>,
    parent: PathBuf,
    provider: i64,
    sealed: Vec<u8>,
    key: Zeroizing<Key>,
}

impl Store {
    pub(crate) fn open(
        provider: Provider,
        account: &str,
        current: impl FnOnce() -> bool,
    ) -> Option<Self> {
        Self::at(private_cache::local_root()?, provider, account, current)
    }

    pub(crate) fn at(
        parent: PathBuf,
        provider: Provider,
        account: &str,
        current: impl FnOnce() -> bool,
    ) -> Option<Self> {
        if account.is_empty() || account.len() > 4096 {
            return None;
        }
        let provider = provider as i64;
        let entropy = digest(&[
            b"PetrMail/account/v1",
            &provider.to_le_bytes(),
            account.as_bytes(),
        ]);
        let mut db = database(&parent)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .ok()?;
        // Never recreate a generation for a login forgotten while restoring.
        if !current() {
            return None;
        }
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT sealed FROM owners WHERE provider=?1 AND length(sealed)<=4096",
                [provider],
                |r| r.get(0),
            )
            .optional()
            .ok()?;
        let mut key = Zeroizing::new([0; 32]);
        let sealed = if let Some(blob) = existing {
            let plain = protect(&blob, &entropy, false)?;
            if plain.len() != 32 {
                return None;
            }
            key.copy_from_slice(&plain);
            blob
        } else {
            getrandom::fill(&mut key[..]).ok()?;
            let blob = protect(&key[..], &entropy, true)?.to_vec();
            tx.execute("INSERT INTO owners VALUES (?1,?2)", params![provider, blob])
                .ok()?;
            blob
        };
        tx.commit().ok()?;
        Some(Self {
            #[cfg(test)]
            on_wait: None,
            parent,
            provider,
            sealed,
            key,
        })
    }

    fn tag(&self, id: &str, subject: &str, body: &str) -> Key {
        digest(&[
            &self.key[..],
            VARIANT,
            id.as_bytes(),
            subject.as_bytes(),
            body.as_bytes(),
        ])
    }

    pub(crate) fn lock_message(&self, id: &str, subject: &str, body: &str) -> Option<MessageLock> {
        use std::fmt::Write;
        // A separate namespace digest keeps even the database tag out of the
        // kernel object name. The account secret changes on disconnect.
        let tag = self.tag(id, subject, body);
        let mut name = String::from(r"Global\PetrMail-A0-");
        for byte in digest(&[b"message-lock", &self.key[..], &tag]) {
            write!(name, "{byte:02x}").ok()?;
        }
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: name is NUL terminated. Request no initial ownership, so
        // newly created and existing objects have identical wait semantics.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        // SAFETY: the handle is live and not shared with another closer.
        let mut status = unsafe { WaitForSingleObject(handle, 0) };
        let waited = status == WAIT_TIMEOUT;
        if waited {
            #[cfg(test)]
            if let Some(notify) = &self.on_wait {
                notify();
            }
            // The isolated supervisor allows 90 s for one inference. Never
            // start a duplicate just because the other process is slow.
            // SAFETY: the handle remains owned here throughout the wait.
            status = unsafe { WaitForSingleObject(handle, 95_000) };
        }
        if !matches!(status, WAIT_OBJECT_0 | WAIT_ABANDONED) {
            // SAFETY: the wait completed without ownership.
            unsafe { CloseHandle(handle) };
            return None;
        }
        let guard = MessageLock { handle, waited };
        // A concurrent disconnect or re-login invalidates this generation.
        let db = database(&self.parent)?;
        db.query_row(
            "SELECT 1 FROM owners WHERE provider=?1 AND sealed=?2",
            params![self.provider, self.sealed],
            |_| Ok(()),
        )
        .ok()?;
        Some(guard)
    }

    pub(crate) fn read(&self, id: &str, subject: &str, body: &str) -> Option<Option<Row>> {
        let tag = self.tag(id, subject, body);
        let db = database(&self.parent)?;
        let payload: Vec<u8> = db
            .query_row(
                "SELECT payload FROM checks JOIN owners USING(provider)
             WHERE provider=?1 AND sealed=?2 AND tag=?3 AND length(payload)<=4096",
                params![self.provider, self.sealed, tag],
                |r| r.get(0),
            )
            .ok()?;
        let plain = protect(&payload, &digest(&[&self.key[..], &tag]), false)?;
        let (version, row): (String, Option<Row>) = serde_json::from_slice(&plain).ok()?;
        if version.is_empty()
            || version.len() > 128
            || row.is_some_and(|r| r.iter().any(|v| !(-2.0..=2.0).contains(v)))
        {
            return None;
        }
        Some(row)
    }

    pub(crate) fn write(
        &self,
        id: &str,
        subject: &str,
        body: &str,
        row: Option<Row>,
    ) -> Option<()> {
        let tag = self.tag(id, subject, body);
        let plain = Zeroizing::new(serde_json::to_vec(&(VERSION, row)).ok()?);
        let payload = protect(&plain, &digest(&[&self.key[..], &tag]), true)?;
        // One atomic statement, after inference. Logout deletes the owner and
        // all rows. A late worker cannot write into a subsequent login.
        let db = database(&self.parent)?;
        let n = db
            .execute(
                "INSERT INTO checks(provider,tag,payload)
             SELECT provider,?3,?4 FROM owners WHERE provider=?1 AND sealed=?2
             ON CONFLICT(provider,tag) DO UPDATE SET payload=excluded.payload",
                params![self.provider, self.sealed, tag, &payload[..]],
            )
            .ok()?;
        (n == 1).then_some(())
    }
}

pub(crate) fn forget(provider: Provider) -> Option<()> {
    erase(&private_cache::local_root()?, provider)
}

#[cfg(test)]
pub(crate) struct Scratch(pub PathBuf);

#[cfg(test)]
impl Scratch {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("petr-a0-{:032x}", {
            let mut b = [0; 16];
            getrandom::fill(&mut b).unwrap();
            u128::from_le_bytes(b)
        }));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

#[cfg(test)]
impl Drop for Scratch {
    fn drop(&mut self) {
        let dir = self.0.join("PetrMail-A0-v1");
        let _ = std::fs::remove_file(dir.join("verdict.db"));
        let _ = std::fs::remove_dir(dir);
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[test]
fn persisted_rows_are_bound_to_identity_and_erased_on_disconnect() {
    use Provider::*;
    let root = Scratch::new();
    let open = |provider, id| Store::at(root.0.clone(), provider, id, || true);
    let account = "private-owner-fixture";
    let ms = open(Microsoft, account).unwrap();
    let bridge = open(Proton, account).unwrap();
    let id = "immutable-fixture";
    let subject = "private-subject-fixture";
    let body = "private-message-fixture";
    let row = Some([0.123456; 15]);
    ms.write(id, subject, body, row).unwrap();
    bridge.write(id, subject, body, None).unwrap();
    assert_eq!(
        open(Microsoft, account).unwrap().read(id, subject, body),
        Some(row)
    );
    assert!(open(Microsoft, "different").is_none());
    assert_eq!(bridge.read(id, subject, body), Some(None));
    assert_eq!(ms.read(id, "edited", body), None);
    assert_eq!(ms.read(id, subject, "edited"), None);
    assert_eq!(ms.read("other", subject, body), None);
    let file = private_cache::prepare(&root.0).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    for secret in [account, id, subject, body, VERSION, "0.123456"] {
        assert!(!bytes.windows(secret.len()).any(|s| s == secret.as_bytes()));
    }
    assert!(!bytes.windows(32).any(|s| s == &ms.key[..]));
    erase(&root.0, Microsoft).unwrap();
    assert!(Store::at(root.0.clone(), Microsoft, account, || false).is_none());
    assert_eq!(ms.read(id, subject, body), None);
    assert_eq!(bridge.read(id, subject, body), Some(None));
    let next = open(Microsoft, account).unwrap();
    assert!(ms.lock_message(id, subject, body).is_none());
    assert!(ms.write(id, subject, body, row).is_none());
    assert_eq!(next.read(id, subject, body), None);
    next.write(id, subject, body, row).unwrap();
    assert_eq!(next.read(id, subject, body), Some(row));
    let db = database(&root.0).unwrap();
    db.execute(
        "UPDATE checks SET payload=zeroblob(64) WHERE provider=1",
        [],
    )
    .unwrap();
    assert_eq!(next.read(id, subject, body), None);
    drop(db);
    let other = root.0.join("link");
    std::fs::hard_link(&file, &other).unwrap();
    assert!(database(&root.0).is_none());
    std::fs::remove_file(other).unwrap();
}

fn erase(parent: &Path, provider: Provider) -> Option<()> {
    if !parent.join("PetrMail-A0-v1").try_exists().ok()? {
        return Some(());
    }
    database(parent)?
        .execute("DELETE FROM owners WHERE provider=?1", [provider as i64])
        .ok()?;
    Some(())
}
