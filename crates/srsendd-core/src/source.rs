//! What a sender offers, collected from the command line.

use std::path::{Path, PathBuf};

use srsendd_proto::limits::{MAX_DEPTH, MAX_ITEMS, MAX_TEXT};
use srsendd_proto::msg::{Ext, Item};
use srsendd_proto::name;
use srsendd_proto::state::OfferAssembler;

use crate::error::{Error, failed};
use crate::send::{ContentItem, Opener};
use crate::sink::unix_seconds;

/// Where the bytes of a file are.
pub(crate) enum Local {
    /// A path, which is checked again when the file is read.
    Path(PathBuf),
    /// A front end opens it when the file is read, so that a folder of
    /// thousands of files holds no descriptors before its turn.
    Open(Opener),
}

/// One item and, for files, where its bytes are.
pub(crate) struct Entry {
    pub(crate) item: Item,
    pub(crate) local: Local,
}

/// Everything to offer, plus what was left out.
pub(crate) struct Source {
    pub(crate) entries: Vec<Entry>,
    pub(crate) skipped: Vec<String>,
}

pub(crate) fn text(body: String) -> Result<Source, Error> {
    if body.is_empty() {
        return Err(Error::Failed("the text is empty".to_string()));
    }
    if body.len() > MAX_TEXT {
        return Err(Error::Failed(format!(
            "text over {MAX_TEXT} bytes: send it as a file instead"
        )));
    }
    let item = Item::Text {
        body,
        ext: Ext::new(),
    };
    Ok(Source {
        entries: vec![Entry {
            item,
            local: Local::Path(PathBuf::new()),
        }],
        skipped: Vec::new(),
    })
}

/// Walks files and folders. Symlinks are never followed.
pub(crate) fn paths(paths: &[PathBuf]) -> Result<Source, Error> {
    let mut source = Source {
        entries: Vec::new(),
        skipped: Vec::new(),
    };
    for path in paths {
        // `.` and `..` have no name of their own: use the directory's.
        let top = match path.file_name() {
            Some(n) => n.to_os_string(),
            None => path
                .canonicalize()
                .ok()
                .and_then(|p| p.file_name().map(Into::into))
                .ok_or_else(|| Error::Failed(format!("{} has no name to send", path.display())))?,
        };
        let top = top.to_str().ok_or_else(|| not_unicode(path))?;
        walk(path, top.to_string(), 0, &mut source)?;
    }
    checked(source)
}

/// Offers items a front end lists itself: no path is read here, only the
/// names and sizes it gives, and each file is opened when its turn comes.
pub(crate) fn items(items: Vec<ContentItem>) -> Result<Source, Error> {
    let mut source = Source {
        entries: Vec::new(),
        skipped: Vec::new(),
    };
    for item in items {
        if source.entries.len() >= MAX_ITEMS as usize {
            return Err(Error::Failed(format!(
                "more than {MAX_ITEMS} files and folders"
            )));
        }
        source.entries.push(match item {
            ContentItem::File {
                path,
                size,
                mtime,
                open,
            } => Entry {
                item: Item::File {
                    path: name::path(&path)
                        .map_err(|e| failed(&format!("cannot send {path}"), e))?,
                    size,
                    mtime,
                    ext: Ext::new(),
                },
                local: Local::Open(open),
            },
            ContentItem::Folder { path } => Entry {
                item: Item::Folder {
                    path: name::path(&path)
                        .map_err(|e| failed(&format!("cannot send {path}"), e))?,
                    ext: Ext::new(),
                },
                local: Local::Path(PathBuf::new()),
            },
        });
    }
    checked(source)
}

/// What every source must satisfy before it is offered.
fn checked(source: Source) -> Result<Source, Error> {
    if source.entries.is_empty() {
        return Err(Error::Failed("nothing to send".to_string()));
    }
    // The same rules the receiver applies, so that a bad name fails here.
    let total = source.entries.iter().map(|e| e.item.size()).sum();
    let mut check = OfferAssembler::new(source.entries.len() as u32, total)
        .map_err(|e| failed("cannot send", e))?;
    for chunk in source.entries.chunks(1024) {
        check
            .push(chunk.iter().map(|e| e.item.clone()).collect(), 0)
            .map_err(|e| failed("cannot send", e))?;
    }
    Ok(source)
}

fn not_unicode(path: &Path) -> Error {
    Error::Failed(format!("name is not valid Unicode: {}", path.display()))
}

fn walk(local: &Path, wire: String, depth: usize, source: &mut Source) -> Result<(), Error> {
    let shown = local.display();
    let meta = std::fs::symlink_metadata(local).map_err(|e| failed(&shown.to_string(), e))?;
    if source.entries.len() >= MAX_ITEMS as usize {
        return Err(Error::Failed(format!(
            "more than {MAX_ITEMS} files and folders"
        )));
    }
    if meta.file_type().is_symlink() {
        source.skipped.push(format!("symlink skipped: {shown}"));
        return Ok(());
    }
    let path = name::path(&wire).map_err(|e| failed(&format!("cannot send {shown}"), e))?;
    if meta.is_file() {
        let mtime = meta.modified().map_or(0, unix_seconds);
        source.entries.push(Entry {
            item: Item::File {
                path,
                size: meta.len(),
                mtime,
                ext: Ext::new(),
            },
            local: Local::Path(local.to_path_buf()),
        });
    } else if meta.is_dir() {
        if depth >= MAX_DEPTH {
            return Err(Error::Failed(format!("folders too deep: {shown}")));
        }
        let mut children = std::fs::read_dir(local)
            .and_then(|d| {
                d.map(|e| e.map(|e| e.file_name()))
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|e| failed(&shown.to_string(), e))?;
        children.sort();
        // Folders with content are implied by the paths below them.
        if children.is_empty() {
            source.entries.push(Entry {
                item: Item::Folder {
                    path,
                    ext: Ext::new(),
                },
                local: Local::Path(local.to_path_buf()),
            });
        }
        for child in children {
            let name = child
                .to_str()
                .ok_or_else(|| not_unicode(&local.join(&child)))?;
            walk(
                &local.join(&child),
                format!("{wire}/{name}"),
                depth + 1,
                source,
            )?;
        }
    } else {
        source
            .skipped
            .push(format!("not a regular file, skipped: {shown}"));
    }
    Ok(())
}
