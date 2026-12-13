mod archive;
mod names;
mod output;
pub mod share;
use anyhow::{bail, ensure, Context, Result};
pub use output::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    path::{Path, PathBuf},
    time::SystemTime,
};
use zip::ZipArchive;

const MAX_ITEMS: usize = 50_000;
const MAX_BYTES: u64 = 100 * 1024 * 1024 * 1024;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub original: String,
    pub name: String,
    pub size: u64,
    pub dir: bool,
    pub blocked: bool,
    pub keep: bool,
    pub notes: Vec<String>,
    #[serde(skip)]
    index: Option<usize>,
    #[serde(skip)]
    modified: Option<SystemTime>,
    #[serde(skip)]
    crc: Option<u32>,
}
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Scan {
    pub source: PathBuf,
    pub archive: bool,
    pub entries: Vec<Entry>,
    pub stem: String,
    #[serde(skip)]
    stamp: Option<SystemTime>,
}
#[derive(Deserialize, Clone, Debug)]
pub struct Choice {
    pub name: String,
    pub keep: bool,
}
#[derive(Deserialize, Clone)]
pub struct Job {
    pub destination: PathBuf,
    pub title: String,
    pub zip: bool,
    pub deep: bool,
    pub choices: Vec<Choice>,
}

fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
fn entry(original: String, dir: bool, size: u64, reason: Option<&str>) -> Entry {
    let base = names::leaf(&original);
    let mut notes = Vec::new();
    if let Some(r) = reason {
        notes.push(r.into());
    }
    if base == ".DS_Store" {
        notes.push("Finder settings · optional".into())
    }
    if base.starts_with("._") || original.split('/').any(|s| s == "__MACOSX") {
        notes.push("Mac metadata · removal may lose data".into());
    }
    let lower = base.to_lowercase();
    if lower == ".git" || lower == ".env" || lower.starts_with(".env.") {
        notes.push("Sensitive · review before sharing".into());
    }
    let keep = reason.is_none() && base != ".DS_Store";
    Entry {
        original,
        name: String::new(),
        dir,
        size,
        blocked: reason.is_some(),
        keep,
        notes,
        index: None,
        modified: None,
        crc: None,
    }
}
fn walk(root: &Path, dir: &Path, out: &mut Vec<Entry>) -> Result<()> {
    for child in fs::read_dir(dir)? {
        let path = child?.path();
        let rel = path
            .strip_prefix(root)?
            .to_str()
            .context("A filename cannot be represented as Unicode")?;
        #[cfg(windows)]
        let rel = &rel.replace('\\', "/");
        ensure!(
            rel.len() <= 4096 && rel.split('/').count() <= 128 && out.len() < MAX_ITEMS,
            "Folder exceeds scan limits"
        );
        let m = fs::symlink_metadata(&path)?;
        let block = link(&m) || !(m.is_dir() || m.is_file());
        let mut e = entry(
            rel.to_string(),
            m.is_dir(),
            if m.is_file() { m.len() } else { 0 },
            block.then_some("Link or special file"),
        );
        e.modified = m.modified().ok();
        out.push(e);
        if m.is_dir() && !block {
            walk(root, &path, out)?;
        }
    }
    Ok(())
}
fn read_archive(path: &Path, out: &mut Vec<Entry>) -> Result<()> {
    let mut z = archive::open(path)?;
    let mut boundary = fs::metadata(path)?.len();
    ensure!(z.len() <= MAX_ITEMS, "Too many ZIP entries");
    let mut dirs = HashSet::new();
    let mut ranges = Vec::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let f = z.by_index_raw(i)?;
        let raw = f.name();
        let end = f
            .data_start()
            .checked_add(f.compressed_size())
            .context("Invalid ZIP range")?;
        boundary = boundary.min(f.central_header_start());
        ranges.push((f.header_start(), end));
        let name = raw.strip_suffix('/').unwrap_or(raw);
        ensure!(
            !name.is_empty() && name.len() <= 4096 && name.split('/').count() <= 128,
            "Invalid ZIP path length"
        );
        let unsafe_path = name.contains('\\')
            || name.split('/').any(|x| matches!(x, "" | "." | ".."))
            || name.contains('\0')
            || name.as_bytes().get(1) == Some(&b':') && name.as_bytes()[0].is_ascii_alphabetic();
        let kind = f.unix_mode().unwrap_or(0) & 0o170000;
        let reason = if unsafe_path {
            Some("Unsafe path")
        } else if !matches!(kind, 0 | 0o100000 | 0o040000) {
            Some("Link or special file")
        } else if !matches!(
            f.compression(),
            zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
        ) {
            Some("Unsupported compression")
        } else {
            None
        };
        total = total
            .checked_add(f.size())
            .context("Archive size overflow")?;
        ensure!(total <= MAX_BYTES, "Archive exceeds 100 GiB limit");
        if reason.is_none() {
            for (p, _) in name.match_indices('/') {
                let parent = &name[..p];
                if dirs.insert(parent.to_string()) {
                    out.push(entry(parent.into(), true, 0, None));
                }
            }
            if f.is_dir() && !dirs.insert(name.to_string()) {
                continue;
            }
        }
        let mut e = entry(name.into(), f.is_dir(), f.size(), reason);
        e.index = Some(i);
        e.crc = Some(f.crc32());
        drop(f);
        if !e.blocked && z.by_index(i).is_err() {
            e.blocked = true;
            e.keep = false;
            e.notes.push("Encrypted or unreadable".into());
        }
        out.push(e);
        ensure!(out.len() <= MAX_ITEMS, "Too many files and folders");
    }
    ensure!(
        ranges.iter().all(|(_, end)| *end <= boundary),
        "ZIP data overlaps directory"
    );
    ranges.sort_unstable();
    ensure!(
        ranges.windows(2).all(|w| w[0].1 <= w[1].0),
        "ZIP entries overlap"
    );
    Ok(())
}
pub fn scan(source: PathBuf) -> Result<Scan> {
    let m = fs::symlink_metadata(&source)?;
    ensure!(
        !link(&m) && (m.is_dir() || m.is_file()),
        "Choose a folder or ZIP, not a link"
    );
    let source = source.canonicalize()?;
    let archive = m.is_file();
    let mut entries = Vec::new();
    if archive {
        read_archive(&source, &mut entries).context("Cannot safely read ZIP")?
    } else {
        walk(&source, &source, &mut entries)?
    }
    entries.sort_by(|a, b| a.original.cmp(&b.original));
    names::suggest(&mut entries);
    let base = if archive {
        source.file_stem()
    } else {
        source.file_name()
    };
    let stem = names::clean(base.and_then(|s| s.to_str()).unwrap_or("Files"));
    Ok(Scan {
        source,
        archive,
        entries,
        stem,
        stamp: m.modified().ok(),
    })
}
