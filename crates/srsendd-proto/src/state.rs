//! What a receiver accepts from a sender: the offer, assembled from frames.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Bound;

use reliakit_validate::ValidationError;

use crate::hash::{Hash, Root, chunk};
use crate::limits::{MAX_ITEMS, MAX_OFFER_BYTES, MAX_TEXT, MAX_TOTAL_BYTES};
use crate::msg::Item;
use crate::name;

/// Why an offer is refused.
#[derive(Debug, Clone)]
pub enum OfferError {
    /// The header or the frames break a limit or contradict each other.
    Invalid(ValidationError),
    /// A name is not safe. Carries the name, not yet escaped.
    Name(String, name::NameError),
    /// Two items use one path, or a file is also used as a folder.
    Duplicate(String),
}

impl core::fmt::Display for OfferError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(e) => {
                f.write_str("offer refused")?;
                for v in e.violations() {
                    write!(f, ": {}", v.message)?;
                }
                Ok(())
            }
            Self::Name(n, e) => write!(f, "offer refused: {e}: {}", name::escape(n, false)),
            Self::Duplicate(n) => {
                write!(
                    f,
                    "offer refused: path used twice: {}",
                    name::escape(n, false)
                )
            }
        }
    }
}

impl core::error::Error for OfferError {}

fn invalid(message: &'static str) -> OfferError {
    OfferError::Invalid(ValidationError::new(message))
}

/// A complete, checked offer. Paths are in NFC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Items in offer order.
    pub items: Vec<Item>,
    /// Sum of the item sizes.
    pub total_bytes: u64,
}

impl Offer {
    /// Identifies the offer, so that a reconnect cannot swap in another one
    /// under an acceptance already given.
    pub fn id(&self) -> Hash {
        let mut root = Root::new();
        for item in &self.items {
            let (kind, text, size, mtime) = match item {
                Item::File {
                    path, size, mtime, ..
                } => (b'f', path, *size, *mtime),
                Item::Folder { path, .. } => (b'd', path, 0, 0),
                Item::Text { body, .. } => (b't', body, 0, 0),
            };
            let mut entry = Vec::with_capacity(text.len() + 17);
            entry.push(kind);
            entry.extend_from_slice(&size.to_le_bytes());
            entry.extend_from_slice(&mtime.to_le_bytes());
            entry.extend_from_slice(text.as_bytes());
            root.push(&chunk(&entry));
        }
        root.finish()
    }
}

/// Collects offer frames and checks every limit as they arrive.
#[derive(Debug)]
pub struct OfferAssembler {
    count: u32,
    declared: u64,
    total: u64,
    bytes: usize,
    items: Vec<Item>,
    /// Path to "is a folder".
    paths: BTreeMap<String, bool>,
}

impl OfferAssembler {
    /// Starts from the offer header. Nothing is allocated from its numbers.
    pub fn new(count: u32, total_bytes: u64) -> Result<Self, OfferError> {
        if count == 0 || count > MAX_ITEMS {
            return Err(invalid("item count is zero or over the limit"));
        }
        if total_bytes > MAX_TOTAL_BYTES {
            return Err(invalid("total size is over the limit"));
        }
        Ok(Self {
            count,
            declared: total_bytes,
            total: 0,
            bytes: 0,
            items: Vec::new(),
            paths: BTreeMap::new(),
        })
    }

    /// Adds one frame of items. `frame_bytes` is its encoded length. Returns
    /// true when the offer is complete.
    pub fn push(&mut self, items: Vec<Item>, frame_bytes: usize) -> Result<bool, OfferError> {
        self.bytes = self.bytes.saturating_add(frame_bytes);
        if self.bytes > MAX_OFFER_BYTES {
            return Err(invalid("offer is over the size limit"));
        }
        if items.is_empty() {
            return Err(invalid("empty item frame"));
        }
        if items.len() > self.count as usize - self.items.len() {
            return Err(invalid("more items than announced"));
        }
        for item in items {
            self.total = self
                .total
                .checked_add(item.size())
                .filter(|t| *t <= self.declared)
                .ok_or_else(|| invalid("items are larger than the announced total"))?;
            let item = match item {
                Item::File {
                    path,
                    size,
                    mtime,
                    ext,
                } => Item::File {
                    path: self.claim(path, false)?,
                    size,
                    mtime,
                    ext,
                },
                Item::Folder { path, ext } => Item::Folder {
                    path: self.claim(path, true)?,
                    ext,
                },
                Item::Text { body, ext } => {
                    if self.count != 1 || body.len() > MAX_TEXT {
                        return Err(invalid("text must be alone and within the size limit"));
                    }
                    Item::Text { body, ext }
                }
            };
            self.items.push(item);
        }
        Ok(self.items.len() == self.count as usize)
    }

    fn claim(&mut self, raw: String, folder: bool) -> Result<String, OfferError> {
        let path = name::path(&raw).map_err(|e| OfferError::Name(raw, e))?;
        // Every parent must be a folder, whether it is listed or not. Only
        // the paths that were sent are kept, each once: a parent is looked up.
        for (i, _) in path.match_indices('/') {
            if self.paths.get(&path[..i]) == Some(&false) {
                return Err(OfferError::Duplicate(path));
            }
        }
        // A file cannot be where something below it made a folder.
        let mut below = path.clone();
        below.push('/');
        let parent = self
            .paths
            .range::<str, _>((Bound::Included(below.as_str()), Bound::Unbounded))
            .next()
            .is_some_and(|(p, _)| p.starts_with(&below));
        if parent && !folder {
            return Err(OfferError::Duplicate(path));
        }
        match self.paths.insert(path.clone(), folder) {
            None => Ok(path),
            // A folder may be listed again.
            Some(true) if folder => Ok(path),
            Some(_) => Err(OfferError::Duplicate(path)),
        }
    }

    /// Bytes of text held for the checks.
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.paths.keys().map(String::len).sum()
    }

    /// The finished offer.
    pub fn finish(self) -> Result<Offer, OfferError> {
        if self.items.len() != self.count as usize || self.total != self.declared {
            return Err(invalid("offer is incomplete or its total is wrong"));
        }
        Ok(Offer {
            items: self.items,
            total_bytes: self.total,
        })
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::vec;

    use super::*;
    use crate::msg::Ext;

    fn file(path: &str, size: u64) -> Item {
        Item::File {
            path: path.into(),
            size,
            mtime: 0,
            ext: Ext::new(),
        }
    }

    #[test]
    fn assembles_an_offer_from_several_frames() {
        let mut a = OfferAssembler::new(100_000, 100_000).unwrap();
        for part in 0..100 {
            let items = (0..1000)
                .map(|i| file(&format!("p/{}", part * 1000 + i), 1))
                .collect();
            assert_eq!(a.push(items, 40_000).unwrap(), part == 99);
        }
        assert_eq!(a.finish().unwrap().items.len(), 100_000);
    }

    #[test]
    fn rejects_counts_and_sizes_over_the_limits_before_any_item() {
        assert!(OfferAssembler::new(4_000_000_000, 0).is_err());
        assert!(OfferAssembler::new(MAX_ITEMS + 1, 0).is_err());
        assert!(OfferAssembler::new(1, MAX_TOTAL_BYTES + 1).is_err());
        assert!(OfferAssembler::new(0, 0).is_err());
    }

    #[test]
    fn rejects_frames_that_contradict_the_header() {
        let new = || OfferAssembler::new(1, 5).unwrap();
        assert!(new().push(vec![file("a", 1), file("b", 1)], 10).is_err());
        assert!(new().push(vec![file("a", 6)], 10).is_err());
        assert!(new().push(vec![], 10).is_err());
        assert!(new().push(vec![file("a", 5)], MAX_OFFER_BYTES + 1).is_err());
        let mut short = new();
        short.push(vec![file("a", 4)], 10).unwrap();
        assert!(short.finish().is_err());
    }

    #[test]
    fn rejects_unsafe_and_repeated_paths() {
        let push = |items: Vec<Item>| {
            OfferAssembler::new(items.len() as u32, 0)
                .unwrap()
                .push(items, 10)
        };
        assert!(matches!(
            push(vec![file("../a", 0)]),
            Err(OfferError::Name(..))
        ));
        assert!(matches!(
            push(vec![file("a", 0), file("a", 0)]),
            Err(OfferError::Duplicate(_))
        ));
        assert!(matches!(
            push(vec![file("a", 0), file("a/b", 0)]),
            Err(OfferError::Duplicate(_))
        ));
        assert!(matches!(
            push(vec![file("a/b", 0), file("a", 0)]),
            Err(OfferError::Duplicate(_))
        ));
        assert!(matches!(
            push(vec![file("é", 0), file("e\u{301}", 0)]),
            Err(OfferError::Duplicate(_))
        ));
        let folder = Item::Folder {
            path: "a".into(),
            ext: Ext::new(),
        };
        assert!(push(vec![file("a/b", 0), folder]).is_ok());
    }

    /// Paths that share no folder, as long and as deep as the limits allow.
    fn deep(n: usize) -> String {
        let mut path = format!("{n:0>255}/{}/{}", "b".repeat(255), "c".repeat(255));
        for _ in 0..28 {
            path.push_str("/ddddddd");
        }
        path.push_str("/e");
        assert_eq!(path.split('/').count(), crate::limits::MAX_DEPTH);
        path
    }

    /// The assembler keeps no more text than it was sent, however the paths
    /// are built. An offer of the largest size still goes through.
    #[test]
    fn what_is_kept_for_the_checks_is_no_more_than_what_was_sent() {
        let per_frame = 60;
        let frame = |first: usize| -> (Vec<Item>, usize) {
            let items: Vec<Item> = (first..first + per_frame)
                .map(|n| file(&deep(n), 0))
                .collect();
            let bytes = items
                .iter()
                .map(|i| match i {
                    Item::File { path, .. } => path.len() + 28,
                    _ => 0,
                })
                .sum::<usize>()
                + 12;
            (items, bytes)
        };
        let frames = MAX_OFFER_BYTES / frame(0).1;
        let count = frames * per_frame;
        assert!(count > 30_000 && count <= MAX_ITEMS as usize, "{count}");
        let mut a = OfferAssembler::new(count as u32, 0).unwrap();
        let mut sent = 0;
        for n in 0..frames {
            let (items, bytes) = frame(n * per_frame);
            assert!(bytes <= crate::limits::MAX_FRAME);
            sent += bytes;
            assert_eq!(a.push(items, bytes).unwrap(), n == frames - 1);
            assert!(
                a.kept() <= sent,
                "after {sent} bytes of offer the checks keep {} bytes",
                a.kept()
            );
        }
        assert_eq!(a.finish().unwrap().items.len(), count);
    }

    /// A file and a folder cannot share a path, in whatever order and however
    /// deep they come, and a folder may be named more than once.
    #[test]
    fn a_file_is_never_also_a_folder() {
        let folder = |path: &str| Item::Folder {
            path: path.into(),
            ext: Ext::new(),
        };
        let push = |items: Vec<Item>| {
            OfferAssembler::new(items.len() as u32, 0)
                .unwrap()
                .push(items, 10)
        };
        for bad in [
            vec![file("a/b/c", 0), file("a", 0)],
            vec![file("a/b/c", 0), file("a/b", 0)],
            vec![file("a", 0), file("a/b/c", 0)],
            vec![file("a/b", 0), file("a/b/c/d", 0)],
            vec![file("a", 0), folder("a")],
            vec![folder("a"), file("a", 0)],
            vec![file("a", 0), folder("a/b")],
            vec![folder("a/b"), file("a", 0)],
        ] {
            assert!(
                matches!(push(bad.clone()), Err(OfferError::Duplicate(_))),
                "{bad:?}"
            );
        }
        for good in [
            vec![folder("a"), folder("a")],
            vec![folder("a/b"), folder("a"), file("a/c", 0)],
            vec![file("a/b", 0), file("a-b", 0), file("a0", 0), folder("a")],
            vec![file("ab", 0), file("a/b", 0), file("a.b/c", 0)],
        ] {
            assert!(push(good.clone()).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn id_changes_with_the_offer() {
        let id = |items: Vec<Item>| {
            Offer {
                items,
                total_bytes: 0,
            }
            .id()
        };
        assert_ne!(id(vec![file("a", 1)]), id(vec![file("a", 2)]));
        assert_ne!(id(vec![file("a", 1)]), id(vec![file("b", 1)]));
    }
}
