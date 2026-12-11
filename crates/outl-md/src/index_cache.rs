//! A [`WorkspaceIndex`] kept warm across calls, revalidated against the
//! files on disk instead of rebuilt from them.
//!
//! [`WorkspaceIndex::build`] reads and parses every `.md` and sidecar in
//! the workspace. On a 3,474-page / 94k-block graph that is 0.7–0.85 s
//! and a 230 MB peak, and the desktop paid it up to four times per page
//! open just to resolve a handful of `((blk-…))` refs (issue #690).
//!
//! [`DiskIndexCache::refresh`] answers the same question for the price
//! of a `stat`: it lists the page files, compares each one's
//! `Fingerprint` (the `.md` and its sidecar) with what it held, and
//! re-reads only the pages that changed, appeared or left.
//!
//! ## Why revalidate rather than invalidate
//!
//! The alternative is a cache that every writer drops. A GUI host has
//! more than a dozen paths that put bytes in `pages/`, several of which
//! never told the backlink index they did (undo, templates, a
//! cross-page move, page delete, the reconcile sweep), and a peer or an
//! external editor writes with no hook at all. Every caller this cache
//! replaces used to read the disk as it is *now*, so the only cache that
//! keeps that promise is one that asks the disk — which also means no
//! writer has to remember it exists.
//!
//! ## What it does not promise
//!
//! - **Reverse refs of unchanged pages.** A page that did not change is
//!   not re-read, so its citations of a block that only now exists gain
//!   no edge until it changes (see [`WorkspaceIndex::patch_pages`]).
//!   `block_refs_to` is the only reader of those edges.
//! - **A rewrite with the same length, timestamp and inode.** Every
//!   outl writer publishes by rename ([`crate::atomic`]), so on Unix a
//!   rewrite is a new inode even when the clock is too coarse to move.
//!   Elsewhere the timestamp alone carries it (NTFS: 100 ns).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::index::{page_files, WorkspaceIndex};
use crate::parse::{parse, ParsedPage};
use crate::sidecar;

/// What identifies one revision of a file without reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
    /// The inode on Unix, `0` elsewhere.
    inode: u64,
}

impl FileStamp {
    fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            inode: inode(&meta),
        })
    }
}

#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(meta)
}

#[cfg(not(unix))]
fn inode(_meta: &std::fs::Metadata) -> u64 {
    0
}

/// One page as the index last read it: its `.md` and its sidecar, the
/// second because block ids and handles come from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fingerprint {
    md: Option<FileStamp>,
    sidecar: Option<FileStamp>,
}

impl Fingerprint {
    fn of(md_path: &Path) -> Self {
        Self {
            md: FileStamp::of(md_path),
            sidecar: FileStamp::of(&sidecar::sidecar_path_for(md_path)),
        }
    }
}

/// What a [`DiskIndexCache::refresh`] did, so a caller (and a test) can
/// see that an unchanged workspace cost no parse.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RefreshStats {
    /// Page files found on disk.
    pub pages: usize,
    /// Pages re-read because they changed or appeared.
    pub patched: usize,
    /// Pages dropped because their file is gone.
    pub removed: usize,
    /// Files left unread by a failure that may pass; they are not
    /// recorded, so the next refresh reads them again.
    pub unread: usize,
}

/// A [`WorkspaceIndex`] plus what it was built from. See the module doc.
#[derive(Debug, Clone)]
pub struct DiskIndexCache {
    root: PathBuf,
    index: WorkspaceIndex,
    seen: HashMap<PathBuf, Fingerprint>,
    last_refresh: Option<RefreshStats>,
}

impl DiskIndexCache {
    /// A full index of `root`: a [`refresh`](Self::refresh) from
    /// nothing, so the first read follows the same rules as every
    /// later one (stamps before reads, unread files retried). The tests
    /// pin it against [`WorkspaceIndex::build`].
    pub fn build(root: &Path) -> Self {
        let mut cache = Self {
            root: root.to_path_buf(),
            index: WorkspaceIndex::default(),
            seen: HashMap::new(),
            last_refresh: None,
        };
        cache.refresh();
        cache.last_refresh = None;
        cache
    }

    /// The workspace this cache indexes.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The index as of the last [`build`](Self::build) or
    /// [`refresh`](Self::refresh).
    pub fn index(&self) -> &WorkspaceIndex {
        &self.index
    }

    /// What the last [`refresh`](Self::refresh) did, `None` when the
    /// index is still the one [`build`](Self::build) made. Lets a host
    /// (and its tests) tell a reused index from a rebuilt one.
    pub fn last_refresh(&self) -> Option<RefreshStats> {
        self.last_refresh
    }

    /// Bring the index up to date with the disk: one `stat` per page
    /// file and sidecar, and a parse only for the pages that changed.
    ///
    /// The fingerprints are taken **before** anything is read, so a file
    /// rewritten mid-refresh is recorded older than the bytes indexed
    /// and the next refresh reads it again. The other order would
    /// record the new stamp over the old content and never look back.
    ///
    /// A file that could not be read for a reason that may pass (an
    /// `EIO`, a permission blip, an iCloud placeholder) is **not**
    /// recorded, so the next refresh reads it again. Recording it would
    /// keep the page out of the index for as long as its stamp holds
    /// still, which a materialised placeholder or a passing error never
    /// moves. A file that is not UTF-8, or a corrupt sidecar, is
    /// recorded: reading it again gives the same answer a build gives.
    pub fn refresh(&mut self) -> RefreshStats {
        let files = page_files(&self.root);
        let mut stats = RefreshStats {
            pages: files.len(),
            ..RefreshStats::default()
        };

        let mut current: HashMap<PathBuf, Fingerprint> = HashMap::with_capacity(files.len());
        let mut dirty: HashSet<String> = HashSet::new();
        for (path, _) in &files {
            let print = Fingerprint::of(path);
            if self.seen.get(path) != Some(&print) {
                dirty.extend(slug_of(path));
            }
            current.insert(path.clone(), print);
        }
        for gone in self.seen.keys().filter(|p| !current.contains_key(*p)) {
            stats.removed += 1;
            dirty.extend(slug_of(gone));
        }
        if dirty.is_empty() {
            self.seen = current;
            self.last_refresh = Some(stats);
            return stats;
        }

        // A slug is re-read whole: every file that carries it, in the
        // order a fresh build walks them. That is what keeps a page
        // that moved between `pages/` and `journals/`, or a slug that
        // lives in both, indexed the way `build` indexes it.
        for slug in &dirty {
            self.index.remove_page(slug);
        }
        let mut unread: Vec<PathBuf> = Vec::new();
        let mut parsed: Vec<(PathBuf, ParsedPage)> = Vec::new();
        for (path, _) in files {
            if !slug_of(&path).is_some_and(|s| dirty.contains(&s)) {
                continue;
            }
            match std::fs::read_to_string(&path) {
                Ok(text) => parsed.push((path, parse(&text))),
                // Not UTF-8: a build skips it too, and always will.
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {}
                Err(_) => unread.push(path),
            }
        }
        stats.patched = parsed.len();
        let pages: Vec<(&Path, &ParsedPage)> =
            parsed.iter().map(|(p, page)| (p.as_path(), page)).collect();
        unread.extend(self.index.patch_pages(&pages));
        stats.unread = unread.len();
        for path in &unread {
            current.remove(path);
        }

        self.seen = current;
        self.last_refresh = Some(stats);
        stats
    }
}

fn slug_of(path: &Path) -> Option<String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string)
}
