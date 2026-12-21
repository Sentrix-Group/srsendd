//! What a sender offers, collected from the command line.

use std::path::{Path, PathBuf};

use srsendd_proto::limits::{MAX_DEPTH, MAX_ITEMS, MAX_TEXT};
use srsendd_proto::msg::{Ext, Item};
use srsendd_proto::name;
use srsendd_proto::state::OfferAssembler;

use crate::error::{Error, failed};
use crate::sink::unix_seconds;

/// One item and, for files, where its bytes are.
pub(crate) struct Entry {
    pub(crate) item: Item,
    pub(crate) local: PathBuf,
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
            local: PathBuf::new(),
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
            local: local.to_path_buf(),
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
                local: local.to_path_buf(),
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
