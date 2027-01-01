//! Persistence of transfer progress, in a redb file in the data directory.

use std::path::Path;

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use srsendd_proto::hash::{Hash, chunk};

use crate::error::{Error, failed};

/// (file key, chunk index) to the chunk's hash, for data already on disk.
const CHUNKS: TableDefinition<(&[u8], u64), &[u8]> = TableDefinition::new("chunks");
/// File key to the final path it was given, written just before the rename.
const DONE: TableDefinition<&[u8], &str> = TableDefinition::new("done");
/// File key to the sender a finished file came from.
const FROM: TableDefinition<&[u8], &[u8]> = TableDefinition::new("from");

fn db<E: std::fmt::Display>(e: E) -> Error {
    failed("resume state", e)
}

/// Identifies one incoming file in one output directory, across restarts.
pub(crate) fn file_key(out: &Path, path: &str, size: u64, mtime: u64) -> Hash {
    let mut id = out.as_os_str().as_encoded_bytes().to_vec();
    id.push(0);
    id.extend_from_slice(path.as_bytes());
    id.push(0);
    id.extend_from_slice(&size.to_le_bytes());
    id.extend_from_slice(&mtime.to_le_bytes());
    chunk(&id)
}

/// Resume records of one output directory.
pub(crate) struct Store(Database);

impl Store {
    pub(crate) fn open(data: &Path, out: &Path) -> Result<Self, Error> {
        let dir = data.join("resume");
        std::fs::create_dir_all(&dir).map_err(db)?;
        let id = chunk(out.as_os_str().as_encoded_bytes());
        let name: String = id[..8].iter().map(|b| format!("{b:02x}")).collect();
        let file = dir.join(format!("{name}.redb"));
        let store = match Database::create(&file) {
            // A run that was killed while the file was being made leaves one that
            // is no database. It holds no usable record: start it again.
            Err(redb::DatabaseError::Storage(redb::StorageError::Io(e)))
                if e.kind() == std::io::ErrorKind::InvalidData =>
            {
                std::fs::remove_file(&file).map_err(db)?;
                Database::create(&file)
            }
            other => other,
        }
        .map_err(|e| failed("resume state (is another srsendd receiving here?)", e))?;
        let write = store.begin_write().map_err(db)?;
        write.open_table(CHUNKS).map_err(db)?;
        write.open_table(DONE).map_err(db)?;
        write.open_table(FROM).map_err(db)?;
        write.commit().map_err(db)?;
        Ok(Self(store))
    }

    /// Records chunks that are already durable in the partial file.
    pub(crate) fn add_chunks(&self, key: &Hash, chunks: &[(u64, Hash)]) -> Result<(), Error> {
        let write = self.0.begin_write().map_err(db)?;
        {
            let mut table = write.open_table(CHUNKS).map_err(db)?;
            for (index, hash) in chunks {
                table
                    .insert((key.as_slice(), *index), hash.as_slice())
                    .map_err(db)?;
            }
        }
        write.commit().map_err(db)
    }

    /// Recorded hashes of the leading chunks, without gaps.
    pub(crate) fn chunks(&self, key: &Hash) -> Result<Vec<Hash>, Error> {
        let read = self.0.begin_read().map_err(db)?;
        let table = read.open_table(CHUNKS).map_err(db)?;
        let mut out = Vec::new();
        for row in table
            .range((key.as_slice(), 0)..=(key.as_slice(), u64::MAX))
            .map_err(db)?
        {
            let (k, v) = row.map_err(db)?;
            let Ok(hash) = Hash::try_from(v.value()) else {
                break;
            };
            if k.value().1 != out.len() as u64 {
                break;
            }
            out.push(hash);
        }
        Ok(out)
    }

    pub(crate) fn done(&self, key: &Hash) -> Result<Option<String>, Error> {
        let read = self.0.begin_read().map_err(db)?;
        let table = read.open_table(DONE).map_err(db)?;
        let row = table.get(key.as_slice()).map_err(db)?;
        Ok(row.map(|v| v.value().to_string()))
    }

    /// Whether the finished file of this key came from this sender.
    pub(crate) fn done_from(&self, key: &Hash, sender: &[u8]) -> Result<bool, Error> {
        let read = self.0.begin_read().map_err(db)?;
        let table = read.open_table(FROM).map_err(db)?;
        let row = table.get(key.as_slice()).map_err(db)?;
        Ok(row.is_some_and(|v| v.value() == sender))
    }

    /// Records the final names of files that are about to be renamed, and the
    /// sender they came from.
    pub(crate) fn set_done<'a>(
        &self,
        files: impl Iterator<Item = (&'a Hash, &'a str)>,
        sender: &[u8],
    ) -> Result<(), Error> {
        let write = self.0.begin_write().map_err(db)?;
        {
            let mut table = write.open_table(DONE).map_err(db)?;
            let mut from = write.open_table(FROM).map_err(db)?;
            for (key, path) in files {
                table.insert(key.as_slice(), path).map_err(db)?;
                from.insert(key.as_slice(), sender).map_err(db)?;
            }
        }
        write.commit().map_err(db)
    }

    /// Drops everything known about these files.
    pub(crate) fn forget(&self, keys: &[Hash]) -> Result<(), Error> {
        let write = self.0.begin_write().map_err(db)?;
        {
            let mut chunks = write.open_table(CHUNKS).map_err(db)?;
            let mut done = write.open_table(DONE).map_err(db)?;
            let mut from = write.open_table(FROM).map_err(db)?;
            for key in keys {
                chunks
                    .retain_in((key.as_slice(), 0)..=(key.as_slice(), u64::MAX), |_, _| {
                        false
                    })
                    .map_err(db)?;
                done.remove(key.as_slice()).map_err(db)?;
                from.remove(key.as_slice()).map_err(db)?;
            }
        }
        write.commit().map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_survive_reopening_and_stop_at_a_gap() {
        let data = std::env::temp_dir().join(format!("srsendd-resume-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let key = file_key(Path::new("/o"), "a", 1, 2);
        {
            let store = Store::open(&data, Path::new("/o")).unwrap();
            store
                .add_chunks(&key, &[(0, [1; 32]), (1, [2; 32]), (3, [3; 32])])
                .unwrap();
            store.set_done([(&key, "a (1)")].into_iter(), b"s").unwrap();
        }
        let store = Store::open(&data, Path::new("/o")).unwrap();
        assert_eq!(store.chunks(&key).unwrap(), [[1; 32], [2; 32]]);
        assert_eq!(store.done(&key).unwrap().as_deref(), Some("a (1)"));
        assert!(store.done_from(&key, b"s").unwrap());
        assert!(!store.done_from(&key, b"t").unwrap());
        store.forget(&[key]).unwrap();
        assert!(store.chunks(&key).unwrap().is_empty());
        assert_eq!(store.done(&key).unwrap(), None);
        assert!(!store.done_from(&key, b"s").unwrap());
        drop(store);
        let _ = std::fs::remove_dir_all(&data);
    }
}

#[cfg(test)]
mod made_by_a_killed_run {
    use super::*;

    #[test]
    fn a_file_that_is_no_database_is_started_again() {
        let dir =
            std::env::temp_dir().join(format!("srsendd-resume-killed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("out");
        let first = Store::open(&dir, &out).unwrap();
        drop(first);
        let file = std::fs::read_dir(dir.join("resume"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        // The first bytes of a database never reached the disk.
        std::fs::write(&file, vec![1u8; 64]).unwrap();
        let again = Store::open(&dir, &out);
        assert!(again.is_ok(), "{:?}", again.err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
