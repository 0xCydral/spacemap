//! Parallel directory walk that builds the size tree.
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Largest files remembered per folder (shown by the interactive mode).
const NODE_TOP: usize = 5;
/// Children kept per folder; only the biggest are ever shown, which frees memory early.
const KEEP_CHILDREN: usize = 50;

/// One folder: allocated size of everything below it, biggest sub-folders first.
#[derive(Default)]
pub struct Node {
    pub name: String,
    pub size: u64,
    /// Non-directory entries in this folder and below.
    pub files: u64,
    /// Allocated bytes and count of the non-directory entries directly in this folder.
    pub own_size: u64,
    pub own_files: u64,
    /// Largest regular files in this folder and below, biggest first.
    pub top: Vec<(u64, PathBuf)>,
    pub children: Vec<Node>,
}

/// Shared state of one scan: filesystem boundary, hard-link set and live counters.
pub struct Ctx {
    dev: u64,
    seen_links: Mutex<HashSet<(u64, u64)>>,
    pub top_files: Mutex<Vec<(u64, PathBuf)>>,
    top_n: usize,
    pub files: AtomicU64,
    pub errors: AtomicU64,
}

impl Ctx {
    pub fn new(dev: u64, top_n: usize) -> Self {
        Self {
            dev,
            seen_links: Mutex::new(HashSet::new()),
            top_files: Mutex::new(Vec::new()),
            top_n,
            files: AtomicU64::new(0),
            errors: AtomicU64::new(0),
        }
    }

    fn offer_file(&self, size: u64, path: &Path) {
        if self.top_n > 0 {
            insert_top(&mut self.top_files.lock().unwrap(), self.top_n, size, path);
        }
    }
}

/// Keeps `top` sorted biggest first and at most `cap` long.
fn insert_top(top: &mut Vec<(u64, PathBuf)>, cap: usize, size: u64, path: &Path) {
    if top.len() < cap || top.last().is_some_and(|l| size > l.0) {
        let at = top.partition_point(|(s, _)| *s >= size);
        top.insert(at, (size, path.to_path_buf()));
        top.truncate(cap);
    }
}

pub fn scan(path: &Path, name: String, ctx: &Ctx) -> Node {
    let mut size = 0;
    let mut own_size = 0;
    let mut own_files = 0;
    let mut top = Vec::new();
    let mut subdirs = Vec::new();
    match fs::read_dir(path) {
        Err(_) => {
            ctx.errors.fetch_add(1, Ordering::Relaxed);
        }
        Ok(entries) => {
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else {
                    ctx.errors.fetch_add(1, Ordering::Relaxed);
                    continue;
                };
                // Stay on one filesystem, so / does not count /proc or other drives.
                if meta.dev() != ctx.dev {
                    continue;
                }
                if meta.is_dir() {
                    size += meta.blocks() * 512;
                    subdirs.push(entry.path());
                    continue;
                }
                // Count a hard-linked file once.
                if meta.nlink() > 1
                    && !ctx
                        .seen_links
                        .lock()
                        .unwrap()
                        .insert((meta.dev(), meta.ino()))
                {
                    continue;
                }
                let bytes = meta.blocks() * 512; // real disk usage, not apparent size
                size += bytes;
                own_size += bytes;
                own_files += 1;
                ctx.files.fetch_add(1, Ordering::Relaxed);
                if meta.is_file() {
                    let file = entry.path();
                    ctx.offer_file(bytes, &file);
                    insert_top(&mut top, NODE_TOP, bytes, &file);
                }
            }
        }
    }
    let mut children: Vec<Node> = subdirs
        .par_iter()
        .map(|p| {
            scan(
                p,
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                ctx,
            )
        })
        .collect();
    size += children.iter().map(|c| c.size).sum::<u64>();
    let files = own_files + children.iter().map(|c| c.files).sum::<u64>();
    for (s, p) in children.iter().flat_map(|c| &c.top) {
        insert_top(&mut top, NODE_TOP, *s, p);
    }
    children.sort_unstable_by_key(|node| Reverse(node.size));
    children.truncate(KEEP_CHILDREN);
    Node {
        name,
        size,
        files,
        own_size,
        own_files,
        top,
        children,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_sums_sizes_and_finds_biggest_file() {
        let dir = std::env::temp_dir().join(format!("spacemap-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("a/b/big"), vec![1u8; 1 << 20]).unwrap();
        fs::write(dir.join("small"), b"x").unwrap();
        let ctx = Ctx::new(fs::metadata(&dir).unwrap().dev(), 1);
        let tree = scan(&dir, "t".into(), &ctx);
        assert!(tree.size >= 1 << 20);
        assert_eq!(tree.children[0].name, "a");
        assert!(tree.children[0].size >= tree.children[0].children[0].size);
        assert!(ctx.top_files.lock().unwrap()[0].1.ends_with("a/b/big"));
        assert_eq!(ctx.files.load(Ordering::Relaxed), 2);
        assert_eq!(tree.files, 2);
        assert_eq!(tree.own_files, 1);
        assert!(tree.top[0].1.ends_with("a/b/big"));
        assert!(tree.children[0].top[0].1.ends_with("a/b/big"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn scan_counts_hard_link_once_and_does_not_follow_symlink() {
        let dir = std::env::temp_dir().join(format!("spacemap-links-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("file");
        let hard_link = dir.join("hard-link");
        let symlink = dir.join("symlink");
        fs::write(&file, vec![1u8; 1 << 16]).unwrap();
        fs::hard_link(&file, &hard_link).unwrap();
        std::os::unix::fs::symlink(&file, &symlink).unwrap();
        let ctx = Ctx::new(fs::metadata(&dir).unwrap().dev(), 10);

        let tree = scan(&dir, "t".into(), &ctx);
        let allocated = |path: &Path| fs::symlink_metadata(path).unwrap().blocks() * 512;
        assert_eq!(tree.size, allocated(&file) + allocated(&symlink));
        assert_eq!(ctx.files.load(Ordering::Relaxed), 2);
        assert_eq!(ctx.top_files.lock().unwrap().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn scan_skips_entries_from_other_filesystems() {
        let dir = std::env::temp_dir().join(format!("spacemap-device-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("file"), b"data").unwrap();
        let ctx = Ctx::new(fs::metadata(&dir).unwrap().dev().wrapping_add(1), 10);

        let tree = scan(&dir, "t".into(), &ctx);
        assert_eq!(tree.size, 0);
        assert_eq!(ctx.files.load(Ordering::Relaxed), 0);
        assert_eq!(ctx.errors.load(Ordering::Relaxed), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
