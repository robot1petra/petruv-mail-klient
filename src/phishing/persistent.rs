//! Synchronous storage boundary for a background task, never the UI thread.
//! Each account has a random generation. Disconnect invalidates every variant.
use super::{
    AnalysisError, AnalysisInput, Category, PhishingDetector, Reason, Risk, Status, Worker,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;

#[derive(Clone, Copy)]
#[repr(i64)]
pub enum Variant {
    Rules = 0,
    MiniLm = 1,
    Qwen = 2,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    pub revision: String,
    pub status: Status,
    pub risk: Risk,
    pub categories: Vec<Category>,
    pub reasons: Vec<Reason>,
    pub elapsed: Duration,
    pub truncated: bool,
}
impl Verdict {
    fn unknown(revision: &str, error: AnalysisError, truncated: bool) -> Self {
        Self {
            revision: revision.to_owned(),
            status: Status::Unknown(error),
            risk: Risk::Unknown,
            categories: vec![],
            reasons: vec![],
            elapsed: Duration::ZERO,
            truncated,
        }
    }
    fn valid(&self) -> bool {
        (self.status == Status::Complete) == (self.risk != Risk::Unknown)
            && self.reasons.len() <= 12
            && self.categories.len() <= 15
            && !self.revision.is_empty()
            && self.revision.len() <= 128
    }
}
pub struct Remembered {
    db: Connection,
    account: [u8; 32],
    generation: Vec<u8>,
    variant: Variant,
    worker: Worker,
}
fn key(value: &str) -> rusqlite::Result<[u8; 32]> {
    if value.trim().is_empty() || value.len() > 4096 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(Sha256::digest(value.as_bytes()).into())
}
impl Remembered {
    pub fn open(
        account: &str,
        variant: Variant,
        detector: impl PhishingDetector,
    ) -> Result<Self, AnalysisError> {
        let root = crate::private_cache::local_root().ok_or(AnalysisError::Unavailable)?;
        Self::at(&root, account, variant, detector)
    }
    pub(super) fn at(
        root: &std::path::Path,
        account: &str,
        variant: Variant,
        detector: impl PhishingDetector,
    ) -> Result<Self, AnalysisError> {
        let path = crate::private_cache::prepare(root).ok_or(AnalysisError::Unavailable)?;
        let account = key(account).map_err(|_| AnalysisError::Invalid)?;
        let worker = Worker::start(detector)?;
        let (db, generation) =
            Self::connect(&path, &account).map_err(|_| AnalysisError::Unavailable)?;
        Ok(Self {
            db,
            account,
            generation,
            variant,
            worker,
        })
    }
    fn connect(
        path: &std::path::Path,
        account: &[u8; 32],
    ) -> rusqlite::Result<(Connection, Vec<u8>)> {
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA trusted_schema=OFF;
            PRAGMA secure_delete=ON;
            PRAGMA temp_store=MEMORY;
            PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS sessions(account BLOB PRIMARY KEY, generation BLOB NOT NULL) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS verdicts(account BLOB NOT NULL,item BLOB NOT NULL,variant INTEGER NOT NULL,
            result BLOB NOT NULL, PRIMARY KEY(account,item,variant)) WITHOUT ROWID;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO sessions VALUES (?,randomblob(16))",
            [account],
        )?;
        let generation = tx.query_row(
            "SELECT generation FROM sessions WHERE account=?",
            [account],
            |r| r.get(0),
        )?;
        tx.commit()?;
        Ok((db, generation))
    }

    /// The caller must handle storage failures as Unknown, without retrying inference.
    pub fn analyze_on_background_thread(
        &mut self,
        immutable_id: &str,
        input: AnalysisInput,
        limit: Duration,
    ) -> Verdict {
        let truncated = input.truncated;
        self.decide(immutable_id, input, limit).unwrap_or_else(|_| {
            Verdict::unknown(self.worker.model.1, AnalysisError::Unavailable, truncated)
        })
    }
    fn decide(
        &mut self,
        id: &str,
        input: AnalysisInput,
        limit: Duration,
    ) -> rusqlite::Result<Verdict> {
        let item = key(id)?;
        let variant = self.variant as i64;
        let version = self.worker.model.1;
        let truncated = input.truncated;
        let failed = |error| Verdict::unknown(version, error, truncated);
        let reservation = failed(AnalysisError::Failed);
        if !reservation.valid() {
            return Ok(failed(AnalysisError::Invalid));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE account=? AND generation=?)",
            params![self.account, self.generation],
            |r| r.get::<_, bool>(0),
        )? {
            return Ok(failed(AnalysisError::Unavailable));
        }
        let stored: Option<Vec<u8>> = tx.query_row(
            "SELECT substr(result,1,4097) FROM verdicts WHERE account=? AND item=? AND variant=?",
            params![self.account,item,variant], |r| r.get(0)
        ).optional()?;
        if let Some(bytes) = stored {
            tx.commit()?;
            return Ok(serde_json::from_slice::<Verdict>(&bytes)
                .ok()
                .filter(|v| bytes.len() <= 4096 && v.valid())
                .unwrap_or_else(|| failed(AnalysisError::Invalid)));
        }
        // Commit Unknown before inference. A crash or second process must never
        // cause an automatic rerun. No transaction spans model work.
        let encode = |v: &Verdict| serde_json::to_vec(v).map_err(|_| rusqlite::Error::InvalidQuery);
        tx.execute(
            "INSERT INTO verdicts VALUES (?,?,?,?)",
            params![self.account, item, variant, encode(&reservation)?],
        )?;
        tx.commit()?;
        let outcome = match self.worker.enqueue(input, None, Some(limit)) {
            Err(e) => failed(e),
            Ok(pending) => match pending.response.recv_timeout(limit) {
                Ok((finished, r)) if finished.duration_since(pending.start) < limit => Verdict {
                    revision: version.to_owned(),
                    status: r.status,
                    risk: r.risk,
                    categories: r.categories,
                    reasons: r.reasons,
                    elapsed: r.elapsed,
                    truncated,
                },
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    failed(AnalysisError::Crashed)
                }
                _ => failed(AnalysisError::Timeout),
            },
        };
        let outcome = if outcome.valid() {
            outcome
        } else {
            failed(AnalysisError::Invalid)
        };
        let written = self.db.execute(
            "UPDATE verdicts SET result=? WHERE account=? AND item=? AND variant=?
            AND EXISTS (SELECT 1 FROM sessions WHERE account=? AND generation=?)",
            params![
                encode(&outcome)?,
                self.account,
                item,
                variant,
                self.account,
                self.generation
            ],
        )?;
        Ok(if written == 1 {
            outcome
        } else {
            failed(AnalysisError::Unavailable)
        })
    }
    pub fn disconnect(mut self) -> Result<(), AnalysisError> {
        self.forget().map_err(|_| AnalysisError::Failed)
    }
    fn forget(&mut self) -> rusqlite::Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "DELETE FROM sessions WHERE account=? AND generation=?",
            params![self.account, self.generation],
        )? == 1
        {
            tx.execute("DELETE FROM verdicts WHERE account=?", [self.account])?;
        }
        tx.commit()
    }
}
