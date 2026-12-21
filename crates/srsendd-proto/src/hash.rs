//! Chunk hashes and the root hash.

use crate::limits::CHUNK;

/// A BLAKE3 hash.
pub type Hash = [u8; 32];

/// Hash of one chunk.
pub fn chunk(data: &[u8]) -> Hash {
    *blake3::hash(data).as_bytes()
}

/// Root of a file: BLAKE3 over its concatenated chunk hashes.
#[derive(Debug, Clone, Default)]
pub struct Root(blake3::Hasher);

impl Root {
    /// An empty root.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the hash of the next chunk.
    pub fn push(&mut self, hash: &Hash) {
        self.0.update(hash);
    }

    /// The root of the chunks added so far.
    pub fn finish(&self) -> Hash {
        *self.0.finalize().as_bytes()
    }
}

/// Number of chunks in a file of `size` bytes.
pub fn chunk_count(size: u64) -> u64 {
    size.div_ceil(CHUNK as u64)
}

/// Length of chunk `index` in a file of `size` bytes.
pub fn chunk_len(size: u64, index: u64) -> usize {
    size.saturating_sub(index.saturating_mul(CHUNK as u64))
        .min(CHUNK as u64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_arithmetic() {
        let c = CHUNK as u64;
        assert_eq!(chunk_count(0), 0);
        assert_eq!(chunk_count(1), 1);
        assert_eq!(chunk_count(c), 1);
        assert_eq!(chunk_count(c + 1), 2);
        assert_eq!(chunk_len(c + 1, 0), CHUNK);
        assert_eq!(chunk_len(c + 1, 1), 1);
        assert_eq!(chunk_len(c + 1, 2), 0);
    }

    #[test]
    fn root_depends_on_order() {
        let (a, b) = (chunk(b"a"), chunk(b"b"));
        let root = |hashes: &[Hash]| {
            let mut r = Root::new();
            hashes.iter().for_each(|h| r.push(h));
            r.finish()
        };
        assert_ne!(root(&[a, b]), root(&[b, a]));
    }
}
