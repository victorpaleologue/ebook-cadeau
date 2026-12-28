//! The two stores: a data directory, or memory for tests.
//!
//! In the directory: `db.json`, one snapshot replaced atomically on each change;
//! `deliveries.jsonl`, the download log, one line per record; `files/<sha256>`, the books;
//! `shelf.lock`, held while a process uses the directory. Every file is flushed to the disk
//! before it replaces the previous one, and is readable by the service's user only.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use super::{Db, DeliveryEvent, StoreError};

/// A stored file.
#[derive(Debug, Clone)]
pub enum Blob {
    /// In memory (tests).
    Memory(Arc<Vec<u8>>),
    /// On disk.
    File {
        /// Where.
        path: PathBuf,
        /// Length.
        len: u64,
    },
}

impl Blob {
    /// Length in bytes.
    #[must_use]
    pub fn len(&self) -> u64 {
        match self {
            Self::Memory(bytes) => u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            Self::File { len, .. } => *len,
        }
    }

    /// Whether it is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The whole content.
    ///
    /// # Errors
    /// When the file cannot be read.
    pub fn read(&self) -> Result<Arc<Vec<u8>>, StoreError> {
        match self {
            Self::Memory(bytes) => Ok(Arc::clone(bytes)),
            Self::File { path, .. } => {
                std::fs::read(path).map(Arc::new).map_err(|e| io_error(path, &e))
            }
        }
    }
}

/// Where records and files live.
pub trait Store: Send + Sync + 'static {
    /// Loads the data set (empty on first start), delivery log included.
    ///
    /// # Errors
    /// When the records are unreadable, corrupt, or missing where they are expected.
    fn load(&self) -> Result<Db, StoreError>;

    /// Persists the data set, except [`Db::deliveries`].
    ///
    /// # Errors
    /// When it cannot be written.
    fn save(&self, db: &Db) -> Result<(), StoreError>;

    /// Adds one record to the delivery log.
    ///
    /// # Errors
    /// When it cannot be written.
    fn append_delivery(&self, event: &DeliveryEvent) -> Result<(), StoreError>;

    /// Replaces the delivery log (retention).
    ///
    /// # Errors
    /// When it cannot be written.
    fn replace_deliveries(&self, events: &[DeliveryEvent]) -> Result<(), StoreError>;

    /// Stores a file under its SHA-256. Idempotent.
    ///
    /// # Errors
    /// [`StoreError::InvalidBlobName`] or an I/O failure.
    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError>;

    /// Stores a copy marked for one gift, which lives as long as its links: the next start
    /// deletes what is left of them, and never takes one for a book.
    ///
    /// # Errors
    /// As [`Store::put_blob`].
    fn put_copy(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        self.put_blob(sha256, bytes)
    }

    /// Opens a stored file or copy.
    ///
    /// # Errors
    /// [`StoreError::InvalidBlobName`] or an I/O failure.
    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError>;

    /// Deletes a stored file (missing is fine).
    ///
    /// # Errors
    /// [`StoreError::InvalidBlobName`] or an I/O failure.
    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError>;

    /// The names of the stored files.
    ///
    /// # Errors
    /// When they cannot be listed.
    fn blob_names(&self) -> Result<Vec<String>, StoreError>;

    /// Whether a write would succeed now (health check).
    ///
    /// # Errors
    /// Why it would not.
    fn probe(&self) -> Result<(), StoreError>;
}

fn is_blob_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn check_blob_name(sha256: &str) -> Result<(), StoreError> {
    if is_blob_name(sha256) { Ok(()) } else { Err(StoreError::InvalidBlobName) }
}

/// Everything in memory (tests and demos).
#[derive(Debug, Default)]
pub struct MemoryStore {
    blobs: Mutex<HashMap<String, Arc<Vec<u8>>>>,
}

impl MemoryStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn blobs(&self) -> MutexGuard<'_, HashMap<String, Arc<Vec<u8>>>> {
        self.blobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Hashes of the stored files, sorted (for tests).
    #[must_use]
    pub fn blob_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.blobs().keys().cloned().collect();
        names.sort();
        names
    }
}

impl Store for MemoryStore {
    fn load(&self) -> Result<Db, StoreError> {
        Ok(Db::default())
    }

    fn save(&self, _db: &Db) -> Result<(), StoreError> {
        Ok(())
    }

    fn append_delivery(&self, _event: &DeliveryEvent) -> Result<(), StoreError> {
        Ok(())
    }

    fn replace_deliveries(&self, _events: &[DeliveryEvent]) -> Result<(), StoreError> {
        Ok(())
    }

    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        check_blob_name(sha256)?;
        self.blobs().entry(sha256.to_owned()).or_insert_with(|| Arc::new(bytes.to_vec()));
        Ok(())
    }

    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError> {
        check_blob_name(sha256)?;
        Ok(self.blobs().get(sha256).cloned().map(Blob::Memory))
    }

    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError> {
        check_blob_name(sha256)?;
        self.blobs().remove(sha256);
        Ok(())
    }

    fn blob_names(&self) -> Result<Vec<String>, StoreError> {
        Ok(Self::blob_names(self))
    }

    fn probe(&self) -> Result<(), StoreError> {
        Ok(())
    }
}

/// The data directory (see the module documentation).
#[derive(Debug)]
pub struct FileStore {
    dir: PathBuf,
    /// Serialises the writes to the delivery log.
    log: Mutex<()>,
    /// Makes temporary names unique within the process.
    counter: AtomicU64,
    /// Held as long as the store exists; the system releases it if the process dies.
    _lock: File,
}

const SNAPSHOT: &str = "db.json";
/// Directory of the copies marked for one gift.
const COPIES: &str = "copies";
const DELIVERIES: &str = "deliveries.jsonl";

fn io_error(path: &Path, error: &std::io::Error) -> StoreError {
    use std::io::ErrorKind;
    let path = path.display().to_string();
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => StoreError::Full { path },
        _ => StoreError::Io { path, message: error.to_string() },
    }
}

/// Creates a directory only its owner can enter, or restricts an existing one.
fn private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    restrict(path, 0o700)
}

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn restrict(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// Makes a rename or a new name in `dir` survive a power cut (nothing to do where
/// directories cannot be opened).
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    if cfg!(unix) { File::open(dir)?.sync_all() } else { Ok(()) }
}

/// Writes a new file next to `path`, flushes it, then renames it over `path`: after a
/// crash or a power cut the file holds either the old content or the new one. The
/// temporary file is removed on failure (a full disk).
///
/// # Errors
/// The first I/O error.
pub(crate) fn write_private(path: &Path, bytes: &[u8], unique: u64) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = path.with_file_name(format!(".{name}.{}-{unique}.tmp", std::process::id()));
    let write = || {
        let mut file = private_options().truncate(true).open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)?;
        path.parent().map_or(Ok(()), sync_dir)
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

impl FileStore {
    /// Opens (creating if needed) the data directory, takes its lock, restricts its
    /// permissions and removes what an interrupted write left.
    ///
    /// # Errors
    /// [`StoreError::InUse`] when another process holds the directory; an I/O failure.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let dir = dir.into();
        let (files, copies) = (dir.join("files"), dir.join(COPIES));
        for directory in [&dir, &files, &copies] {
            private_dir(directory).map_err(|e| io_error(directory, &e))?;
        }
        let lock_path = dir.join("shelf.lock");
        let lock = private_options()
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| io_error(&lock_path, &e))?;
        if fs4::FileExt::try_lock(&lock).is_err() {
            return Err(StoreError::InUse { path: lock_path.display().to_string() });
        }
        // No link survives a restart, so no marked copy is needed any more.
        std::fs::remove_dir_all(&copies)
            .and_then(|()| private_dir(&copies))
            .map_err(|e| io_error(&copies, &e))?;
        for directory in [&dir, &files] {
            let entries = std::fs::read_dir(directory).map_err(|e| io_error(directory, &e))?;
            for entry in entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())) {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "tmp") {
                    let _ = std::fs::remove_file(&path);
                } else {
                    restrict(&path, 0o600).map_err(|e| io_error(&path, &e))?;
                }
            }
        }
        Ok(Self { dir, log: Mutex::new(()), counter: AtomicU64::new(0), _lock: lock })
    }

    /// The data directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether the directory holds no records yet. A new directory where records are
    /// expected usually means a wrong path or an unmounted disk.
    #[must_use]
    pub fn is_new(&self) -> bool {
        !self.dir.join(SNAPSHOT).exists()
    }

    /// Writes a small file only the service's user can read (a generated secret).
    ///
    /// # Errors
    /// An I/O failure.
    pub fn write_secret(&self, path: &Path, text: &str) -> Result<(), StoreError> {
        self.write(path, text.as_bytes())
    }

    fn blob_path(&self, sha256: &str) -> Result<PathBuf, StoreError> {
        check_blob_name(sha256)?;
        Ok(self.dir.join("files").join(sha256))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
        let unique = self.counter.fetch_add(1, Ordering::Relaxed);
        write_private(path, bytes, unique).map_err(|e| io_error(path, &e))
    }

    fn log(&self) -> MutexGuard<'_, ()> {
        self.log.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Reads the delivery log. A last line cut by a crash is dropped; any other unreadable
/// line means the file is damaged.
fn parse_deliveries(path: &Path, text: &str) -> Result<Vec<DeliveryEvent>, StoreError> {
    let complete = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut events = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        match serde_json::from_str(line) {
            Ok(event) => events.push(event),
            Err(_) if index + 1 == lines.len() && !complete => {
                tracing::warn!("the last line of the delivery log was cut; dropped");
            }
            Err(e) => {
                let at = format!("{}: line {}: {e}", path.display(), index + 1);
                return Err(StoreError::Corrupt(at));
            }
        }
    }
    Ok(events)
}

impl Store for FileStore {
    fn load(&self) -> Result<Db, StoreError> {
        let path = self.dir.join(SNAPSHOT);
        let log = self.dir.join(DELIVERIES);
        let mut db: Db = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| StoreError::Corrupt(format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Books or a log without records: starting empty would erase them.
                if log.exists() || !Store::blob_names(self)?.is_empty() {
                    return Err(StoreError::Corrupt(format!(
                        "{} is missing, but the directory holds files",
                        path.display()
                    )));
                }
                return Ok(Db::default());
            }
            Err(e) => return Err(io_error(&path, &e)),
        };
        if db.version > Db::VERSION {
            return Err(StoreError::Corrupt(format!(
                "{} was written by a newer version ({})",
                path.display(),
                db.version
            )));
        }
        // Version 0 kept the delivery log in the snapshot: it is read from there until the
        // migrated snapshot is written.
        if db.version >= 2 {
            db.deliveries = match std::fs::read_to_string(&log) {
                Ok(text) => parse_deliveries(&log, &text)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(io_error(&log, &e)),
            };
        }
        Ok(db)
    }

    fn save(&self, db: &Db) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec(db).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        self.write(&self.dir.join(SNAPSHOT), &bytes)
    }

    fn append_delivery(&self, event: &DeliveryEvent) -> Result<(), StoreError> {
        let path = self.dir.join(DELIVERIES);
        let mut line = serde_json::to_vec(event).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        line.push(b'\n');
        let _guard = self.log();
        let append = || {
            let mut file = private_options().append(true).open(&path)?;
            let before = file.metadata()?.len();
            let written = file.write_all(&line).and_then(|()| file.sync_data());
            if written.is_err() {
                // Half a line in the middle of the log would make it unreadable.
                let _ = file.set_len(before);
            }
            written
        };
        append().map_err(|e| io_error(&path, &e))
    }

    fn replace_deliveries(&self, events: &[DeliveryEvent]) -> Result<(), StoreError> {
        let mut text = Vec::new();
        for event in events {
            serde_json::to_writer(&mut text, event)
                .map_err(|e| StoreError::Corrupt(e.to_string()))?;
            text.push(b'\n');
        }
        let _guard = self.log();
        self.write(&self.dir.join(DELIVERIES), &text)
    }

    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self.blob_path(sha256)?;
        if path.is_file() {
            return Ok(());
        }
        self.write(&path, bytes)
    }

    fn put_copy(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        check_blob_name(sha256)?;
        self.write(&self.dir.join(COPIES).join(sha256), bytes)
    }

    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError> {
        for path in [self.blob_path(sha256)?, self.dir.join(COPIES).join(sha256)] {
            match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() => {
                    return Ok(Some(Blob::File { len: meta.len(), path }));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_error(&path, &e)),
            }
        }
        Ok(None)
    }

    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError> {
        for path in [self.blob_path(sha256)?, self.dir.join(COPIES).join(sha256)] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_error(&path, &e)),
            }
        }
        Ok(())
    }

    fn blob_names(&self) -> Result<Vec<String>, StoreError> {
        let files = self.dir.join("files");
        let entries = std::fs::read_dir(&files).map_err(|e| io_error(&files, &e))?;
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| is_blob_name(n))
            .collect();
        names.sort();
        Ok(names)
    }

    fn probe(&self) -> Result<(), StoreError> {
        let path = self.dir.join("health");
        self.write(&path, b"ok\n")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::store::{BlockEntry, BlockKind};

    fn entry() -> BlockEntry {
        BlockEntry {
            kind: BlockKind::Isbn,
            value: "9782070360024".to_owned(),
            added_at: 1,
            notice_id: "n_1".to_owned(),
        }
    }

    fn event(at: i64) -> DeliveryEvent {
        DeliveryEvent {
            at,
            gift_id: "c_1".to_owned(),
            client: Some("ab".to_owned()),
            link: "0".to_owned(),
            claim: 1,
            method: "GET".to_owned(),
            marked: false,
        }
    }

    #[test]
    fn file_store_round_trips_and_refuses_odd_names() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::open(dir.path()).unwrap();
        assert!(store.is_new());
        assert_eq!(store.load().unwrap(), Db::default());
        let mut db = Db { version: Db::VERSION, ..Db::default() };
        db.blocklist.push(entry());
        store.save(&db).unwrap();
        store.append_delivery(&event(1)).unwrap();
        store.append_delivery(&event(2)).unwrap();
        assert!(!store.is_new());
        let loaded = store.load().unwrap();
        assert_eq!(loaded.blocklist, db.blocklist);
        assert_eq!(loaded.deliveries, [event(1), event(2)]);
        store.replace_deliveries(&[event(2)]).unwrap();
        assert_eq!(store.load().unwrap().deliveries, [event(2)]);
        let hash = ebc_partner::sha256_hex(b"book");
        store.put_blob(&hash, b"book").unwrap();
        assert_eq!(store.open_blob(&hash).unwrap().unwrap().len(), 4);
        assert_eq!(*store.open_blob(&hash).unwrap().unwrap().read().unwrap(), b"book");
        assert_eq!(Store::blob_names(&store).unwrap(), std::slice::from_ref(&hash));
        store.delete_blob(&hash).unwrap();
        assert!(store.open_blob(&hash).unwrap().is_none());
        store.delete_blob(&hash).unwrap();
        for bad in ["../db.json", "", "ABC", &"g".repeat(64), &hash.to_uppercase()] {
            assert_eq!(store.put_blob(bad, b"x"), Err(StoreError::InvalidBlobName), "{bad}");
        }
        store.probe().unwrap();
        std::fs::write(dir.path().join(SNAPSHOT), b"{not json").unwrap();
        assert!(matches!(store.load(), Err(StoreError::Corrupt(_))));
    }

    #[test]
    fn a_second_store_on_the_directory_is_refused_until_the_first_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let first = FileStore::open(dir.path()).unwrap();
        assert!(matches!(FileStore::open(dir.path()), Err(StoreError::InUse { .. })));
        drop(first);
        assert!(FileStore::open(dir.path()).is_ok());
    }

    #[test]
    fn missing_records_next_to_files_stop_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::open(dir.path()).unwrap();
        store.put_blob(&ebc_partner::sha256_hex(b"book"), b"book").unwrap();
        assert!(matches!(store.load(), Err(StoreError::Corrupt(why)) if why.contains("missing")));
        let newer = Db { version: Db::VERSION + 1, ..Db::default() };
        store.save(&newer).unwrap();
        assert!(matches!(store.load(), Err(StoreError::Corrupt(why)) if why.contains("newer")));
    }

    #[test]
    fn a_line_cut_by_a_crash_is_dropped_and_leftovers_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::open(dir.path()).unwrap();
        store.save(&Db { version: Db::VERSION, ..Db::default() }).unwrap();
        store.append_delivery(&event(1)).unwrap();
        let log = dir.path().join(DELIVERIES);
        let mut text = std::fs::read(&log).unwrap();
        text.extend_from_slice(b"{\"at\":2,\"gif");
        std::fs::write(&log, &text).unwrap();
        std::fs::write(dir.path().join(".db.json.1-1.tmp"), b"half").unwrap();
        assert_eq!(store.load().unwrap().deliveries, [event(1)]);
        drop(store);
        let store = FileStore::open(dir.path()).unwrap();
        assert!(!dir.path().join(".db.json.1-1.tmp").exists());
        std::fs::write(&log, b"{\"at\":2,\"gif\n{}\n").unwrap();
        assert!(matches!(store.load(), Err(StoreError::Corrupt(_))));
    }

    /// `/dev/full` answers "no space left" to every write.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_recognised_and_leaves_no_partial_file() {
        let error = std::fs::write("/dev/full", b"x").unwrap_err();
        assert!(matches!(io_error(Path::new("x"), &error), StoreError::Full { .. }));
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::open(dir.path()).unwrap();
        store.save(&Db { version: Db::VERSION, ..Db::default() }).unwrap();
        // A directory in place of the temporary file: the write fails.
        let blocked = dir.path().join("missing").join("db.json");
        assert!(write_private(&blocked, b"x", 0).is_err());
        assert!(store.load().is_ok());
    }
}
