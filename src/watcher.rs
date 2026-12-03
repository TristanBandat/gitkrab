//! Tells the worker when something relevant happened in the repository.
//!
//! The kernel reports changes per directory (inotify). Directories are also
//! the right thing to watch because git never overwrites a file like `HEAD`.
//! It writes `HEAD.lock` and renames it, and a watch on the old file would go
//! silent after the first change.
//!
//! On Windows, watching a directory keeps it open, and then git may be unable
//! to delete it when switching branches. But Windows can watch a whole tree at
//! once, so there we do that and ignore the events that don't matter.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use notify::event::EventKindMask;
use notify::{Config, ErrorKind, Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::git::{Repo, Tracked};
use crate::worker::Message;

const WATCH_TREES: bool = cfg!(windows);

/// What an event means for the worker.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Relevance {
    /// Something changed that the user can see.
    pub refresh: bool,
    /// The set of watched directories may be out of date.
    pub rescan: bool,
}

pub struct RepoWatcher {
    watcher: RecommendedWatcher,
    git_dir: PathBuf,
    common_dir: PathBuf,
    tracked: Tracked,
    watched: HashSet<PathBuf>,
}

impl RepoWatcher {
    pub fn new(repo: &Repo, sender: Sender<Message>) -> notify::Result<RepoWatcher> {
        // CORE leaves out "file was opened" and "file was read". Our own git
        // commands cause those, so reacting to them would never end.
        let config = Config::default().with_event_kinds(EventKindMask::CORE);
        let handler = move |event| {
            // Fails only while the program is shutting down.
            let _ = sender.send(Message::File(event));
        };
        let mut watcher = RecommendedWatcher::new(handler, config)?;

        if WATCH_TREES {
            for dir in outermost(&[&repo.root, &repo.git_dir, &repo.common_dir]) {
                watcher.watch(dir, RecursiveMode::Recursive)?;
            }
            return Ok(RepoWatcher::with(watcher, repo));
        }

        // `objects` is left out on purpose: new objects are only visible once
        // a ref points at them.
        for dir in HashSet::from([&repo.git_dir, &repo.common_dir]) {
            watcher.watch(dir, RecursiveMode::NonRecursive)?;
            for name in ["refs", "reftable"] {
                let dir = dir.join(name);
                if dir.is_dir() {
                    watcher.watch(&dir, RecursiveMode::Recursive)?;
                }
            }
        }
        Ok(RepoWatcher::with(watcher, repo))
    }

    fn with(watcher: RecommendedWatcher, repo: &Repo) -> RepoWatcher {
        RepoWatcher {
            watcher,
            git_dir: repo.git_dir.clone(),
            common_dir: repo.common_dir.clone(),
            tracked: Tracked::default(),
            watched: HashSet::new(),
        }
    }

    /// Watches exactly the directories that contain tracked files. That skips
    /// ignored ones such as `target` and `node_modules`.
    pub fn set_tracked(&mut self, tracked: Tracked) -> notify::Result<()> {
        self.tracked = tracked;
        if WATCH_TREES {
            return Ok(());
        }
        let outdated: Vec<PathBuf> = self.watched.difference(&self.tracked.dirs).cloned().collect();
        for dir in outdated {
            // This fails if the directory was deleted, which is fine.
            let _ = self.watcher.unwatch(&dir);
            self.watched.remove(&dir);
        }
        for dir in &self.tracked.dirs {
            if self.watched.contains(dir) {
                continue;
            }
            match self.watcher.watch(dir, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    self.watched.insert(dir.clone());
                }
                // Tracked, but deleted from disk. Its parent is watched, so we
                // learn about it when it comes back.
                Err(error) if is_missing(&error) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub fn relevance(&mut self, event: &Event) -> Relevance {
        if event.need_rescan() {
            // The kernel dropped events, so anything may have changed.
            return Relevance { refresh: true, rescan: true };
        }
        let mut result = Relevance::default();
        for path in &event.paths {
            let one = self.path_relevance(path);
            result.refresh |= one.refresh;
            result.rescan |= one.rescan;
        }
        result
    }

    fn path_relevance(&mut self, path: &Path) -> Relevance {
        for dir in [&self.git_dir, &self.common_dir] {
            if let Ok(inside) = path.strip_prefix(dir) {
                return git_dir_relevance(inside);
            }
        }
        if self.tracked.dirs.contains(path) {
            // The directory itself was created, deleted or moved. Forget the
            // watches in it, so that they are set up again.
            self.watched.retain(|dir| !dir.starts_with(path));
            return Relevance { refresh: true, rescan: true };
        }
        Relevance { refresh: self.tracked.files.contains(path), rescan: false }
    }
}

/// Leaves out directories that are inside another one of the list.
fn outermost<'a>(dirs: &[&'a Path]) -> HashSet<&'a Path> {
    let inside_another = |dir: &Path| dirs.iter().any(|d| *d != dir && dir.starts_with(d));
    dirs.iter().copied().filter(|dir| !inside_another(dir)).collect()
}

/// `path` is relative to the git directory.
fn git_dir_relevance(path: &Path) -> Relevance {
    if path.extension().is_some_and(|extension| extension == "lock") {
        return Relevance::default();
    }
    let first = path.iter().next().and_then(|name| name.to_str()).unwrap_or_default();
    Relevance {
        refresh: matches!(
            first,
            "HEAD" | "index" | "packed-refs" | "refs" | "reftable" | "shallow"
        ),
        rescan: first == "index",
    }
}

fn is_missing(error: &notify::Error) -> bool {
    match &error.kind {
        ErrorKind::PathNotFound => true,
        ErrorKind::Io(error) => {
            matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_directories_are_watched_once() {
        let [root, git_dir, other] = ["/a", "/a/.git", "/ab"].map(Path::new);
        assert_eq!(outermost(&[root, git_dir, git_dir]), HashSet::from([root]));
        assert_eq!(outermost(&[root, other, other]), HashSet::from([root, other]));
        assert_eq!(outermost(&[root, root]), HashSet::from([root]));
    }

    #[test]
    fn only_some_files_in_the_git_dir_matter() {
        let refresh = |path: &str| git_dir_relevance(Path::new(path)).refresh;
        assert!(refresh("HEAD"));
        assert!(refresh("refs/heads/feature/x"));
        assert!(!refresh("HEAD.lock"));
        assert!(!refresh("refs/heads/main.lock"));
        assert!(!refresh("COMMIT_EDITMSG"));
        assert!(!refresh("FETCH_HEAD"));
    }
}
