//! Runs real git commands in temporary repositories and checks that the
//! worker reports each change on its own.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gitkrab::git::{DiffTarget, Repo};
use gitkrab::snapshot::{RowKind, Snapshot};
use gitkrab::worker::{Update, Worker};
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        // Keep the user's own git configuration out of the tests.
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?} failed: {errors}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit(dir: &Path, file: &str, message: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, message).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", message]);
}

struct Fixture {
    dir: PathBuf,
    updates: async_channel::Receiver<Update>,
    _worker: Worker,
    _temp: Option<TempDir>,
}

impl Fixture {
    /// A repository with two commits, already being watched.
    fn new() -> Fixture {
        Fixture::with_setup(&["init", "-b", "main", "repo"], |_| {})
    }

    fn with_setup(init: &[&str], setup: impl Fn(&Path)) -> Fixture {
        let temp = TempDir::new().unwrap();
        git(temp.path(), init);
        let dir = temp.path().join("repo");
        commit(&dir, "a.txt", "one");
        commit(&dir, "sub/b.txt", "two");
        setup(&dir);
        let mut fixture = Fixture::watch(&dir);
        fixture._temp = Some(temp);
        fixture
    }

    fn watch(dir: &Path) -> Fixture {
        let (worker, updates) = Worker::start(Repo::discover(dir).unwrap());
        let fixture = Fixture { dir: dir.to_path_buf(), updates, _worker: worker, _temp: None };
        fixture.next(Duration::from_secs(5)).expect("no first update");
        fixture.settle();
        fixture
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.dir, args)
    }

    fn next(&self, timeout: Duration) -> Option<Update> {
        let end = Instant::now() + timeout;
        while Instant::now() < end {
            if let Ok(update) = self.updates.try_recv() {
                assert_eq!(update.warning, None);
                return Some(update);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// Waits until no more updates arrive.
    fn settle(&self) {
        while self.next(Duration::from_millis(600)).is_some() {}
    }

    /// Requires an update that fulfils the condition within 2 seconds.
    #[track_caller]
    fn expect(&self, what: &str, condition: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
        let end = Instant::now() + Duration::from_secs(2);
        let mut last = None;
        while let Some(update) = self.next(end.saturating_duration_since(Instant::now())) {
            if condition(&update.snapshot) {
                return update.snapshot;
            }
            last = Some(update.snapshot);
        }
        panic!("not updated after: {what}; last update: {last:#?}");
    }
}

fn subjects(snapshot: &Snapshot) -> Vec<&str> {
    snapshot.rows.iter().map(|row| row.subject()).collect()
}

fn has_ref(snapshot: &Snapshot, name: &str) -> bool {
    snapshot.rows.iter().any(|row| row.refs.iter().any(|r| r.name == name))
}

/// The subject of the commit a ref points at.
fn ref_subject<'a>(snapshot: &'a Snapshot, name: &str) -> Option<&'a str> {
    let row = snapshot.rows.iter().find(|row| row.refs.iter().any(|r| r.name == name))?;
    Some(row.subject())
}

fn has_row(snapshot: &Snapshot, kind: RowKind) -> bool {
    snapshot.rows.iter().any(|row| row.kind == kind)
}

#[test]
fn commit_and_amend() {
    let f = Fixture::new();
    commit(&f.dir, "c.txt", "three");
    f.expect("commit", |s| subjects(s) == ["three", "two", "one"]);
    f.git(&["commit", "--amend", "-m", "better three"]);
    f.expect("amend", |s| subjects(s) == ["better three", "two", "one"]);
}

#[test]
fn first_commit_in_an_empty_repository() {
    let temp = TempDir::new().unwrap();
    git(temp.path(), &["init", "-b", "main"]);
    let f = Fixture::watch(temp.path());
    commit(&f.dir, "a.txt", "first");
    f.expect("first commit", |s| subjects(s) == ["first"]);
}

#[test]
fn switching_branches_and_detaching_head() {
    let f = Fixture::new();
    f.git(&["switch", "-c", "feature/x"]);
    f.expect("switch -c", |s| {
        s.head.branch.as_deref() == Some("feature/x") && has_ref(s, "feature/x")
    });
    f.git(&["checkout", "main"]);
    f.expect("checkout", |s| s.head.branch.as_deref() == Some("main"));
    f.git(&["checkout", "--detach", "HEAD~1"]);
    f.expect("detach", |s| {
        s.head.branch.is_none() && s.rows.iter().any(|r| r.is_head && r.subject() == "one")
    });
}

#[test]
fn creating_and_deleting_branches_and_tags() {
    let f = Fixture::new();
    f.git(&["branch", "topic"]);
    f.expect("branch", |s| has_ref(s, "topic"));
    f.git(&["branch", "-D", "topic"]);
    f.expect("branch -D", |s| !has_ref(s, "topic"));
    f.git(&["tag", "-a", "v1", "-m", "version 1", "HEAD~1"]);
    f.expect("tag -a", |s| ref_subject(s, "v1") == Some("one"));
    f.git(&["tag", "-d", "v1"]);
    f.expect("tag -d", |s| !has_ref(s, "v1"));
}

#[test]
fn merge_rebase_and_reset() {
    let f = Fixture::new();
    f.git(&["switch", "-c", "topic", "HEAD~1"]);
    commit(&f.dir, "t.txt", "topic work");
    f.git(&["switch", "main"]);
    f.git(&["merge", "topic", "-m", "merge topic"]);
    f.expect("merge", |s| s.rows[0].subject() == "merge topic" && s.rows.len() == 4);
    f.git(&["reset", "--hard", "HEAD~1"]);
    f.expect("reset", |s| ref_subject(s, "main") == Some("two") && s.rows.len() == 3);
    f.git(&["switch", "topic"]);
    f.git(&["rebase", "main"]);
    f.expect("rebase", |s| subjects(s) == ["topic work", "two", "one"]);
}

#[test]
fn stash() {
    let f = Fixture::new();
    fs::write(f.dir.join("a.txt"), "changed").unwrap();
    f.git(&["stash"]);
    f.expect("stash", |s| has_ref(s, "stash"));
    f.git(&["stash", "drop"]);
    f.expect("stash drop", |s| !has_ref(s, "stash"));
}

#[test]
fn fetch_and_push() {
    let f = Fixture::new();
    let temp = TempDir::new().unwrap();
    let remote = temp.path().join("remote.git");
    let remote = remote.to_str().unwrap();
    git(temp.path(), &["init", "--bare", "-b", "main", remote]);
    f.git(&["remote", "add", "origin", remote]);
    f.git(&["push", "-u", "origin", "main"]);
    f.expect("push", |s| ref_subject(s, "origin/main") == Some("two"));

    git(temp.path(), &["clone", remote, "colleague"]);
    let colleague = temp.path().join("colleague");
    commit(&colleague, "x.txt", "from a colleague");
    git(&colleague, &["push"]);
    f.git(&["fetch"]);
    f.expect("fetch", |s| {
        ref_subject(s, "origin/main") == Some("from a colleague")
            && ref_subject(s, "main") == Some("two")
    });
    f.git(&["pull", "--ff-only"]);
    f.expect("pull", |s| ref_subject(s, "main") == Some("from a colleague"));
}

#[test]
fn changes_after_packing_refs() {
    let f = Fixture::new();
    f.git(&["branch", "topic"]);
    f.git(&["pack-refs", "--all"]);
    f.expect("pack-refs", |s| has_ref(s, "topic") && has_ref(s, "main"));
    f.git(&["branch", "-D", "topic"]);
    f.expect("deleting a packed branch", |s| !has_ref(s, "topic"));
    commit(&f.dir, "c.txt", "three");
    f.expect("commit", |s| ref_subject(s, "main") == Some("three"));
}

#[test]
fn reftable_repository() {
    let init = ["init", "--ref-format=reftable", "-b", "main", "repo"];
    let f = Fixture::with_setup(&init, |_| {});
    commit(&f.dir, "c.txt", "three");
    f.expect("commit", |s| ref_subject(s, "main") == Some("three"));
    f.git(&["switch", "-c", "topic"]);
    f.expect("switch", |s| s.head.branch.as_deref() == Some("topic"));
}

#[test]
fn sha256_repository() {
    let init = ["init", "--object-format=sha256", "-b", "main", "repo"];
    let f = Fixture::with_setup(&init, |_| {});
    commit(&f.dir, "c.txt", "three");
    commit(&f.dir, "d.txt", "four");
    let snapshot = f.expect("commits", |s| ref_subject(s, "main") == Some("four"));
    assert_eq!(subjects(&snapshot)[..2], ["four", "three"]);
    // The commit IDs are 64 characters long instead of 40.
    let head = f.git(&["rev-parse", "HEAD"]);
    assert_eq!(head.len(), 64);
    assert!(
        snapshot.rows.iter().any(|row| matches!(&row.kind, RowKind::Commit(c) if c.id == head))
    );

    let repo = Repo::discover(&f.dir).unwrap();
    let text = repo.diff(&DiffTarget::Commit(head)).unwrap();
    assert!(text.contains("+four"), "{text}");
}

#[test]
fn linked_worktree() {
    let main = Fixture::new();
    main.git(&["worktree", "add", "-b", "side", "../linked"]);
    let linked = Fixture::watch(&main.dir.parent().unwrap().join("linked"));
    assert_eq!(Repo::discover(&linked.dir).unwrap().refs().unwrap().head.branch.unwrap(), "side");

    commit(&linked.dir, "c.txt", "in the worktree");
    linked.expect("own commit", |s| ref_subject(s, "side") == Some("in the worktree"));
    main.expect("commit in other worktree", |s| ref_subject(s, "side") == Some("in the worktree"));
    commit(&main.dir, "d.txt", "in main");
    linked.expect("commit in main", |s| ref_subject(s, "main") == Some("in main"));
    linked.git(&["checkout", "--detach"]);
    linked.expect("detach", |s| s.head.branch.is_none());
}

#[test]
fn editing_and_staging_tracked_files() {
    let f = Fixture::new();
    let file = f.dir.join("sub/b.txt");
    fs::write(&file, "edited").unwrap();
    f.expect("edit", |s| has_row(s, RowKind::Unstaged) && !has_row(s, RowKind::Staged));
    f.git(&["add", "."]);
    f.expect("add", |s| !has_row(s, RowKind::Unstaged) && has_row(s, RowKind::Staged));
    fs::write(&file, "edited again").unwrap();
    f.expect("second edit", |s| has_row(s, RowKind::Unstaged) && has_row(s, RowKind::Staged));
    f.git(&["reset", "--hard"]);
    f.expect("reset", |s| subjects(s) == ["two", "one"]);

    // Many editors save by writing a new file and renaming it.
    let temporary = f.dir.join("sub/.b.txt.swp");
    fs::write(&temporary, "renamed").unwrap();
    fs::rename(&temporary, &file).unwrap();
    f.expect("save by rename", |s| has_row(s, RowKind::Unstaged));
}

#[test]
fn recreated_directories_are_watched_again() {
    let f = Fixture::new();
    fs::remove_dir_all(f.dir.join("sub")).unwrap();
    f.expect("rm -r", |s| has_row(s, RowKind::Unstaged));
    f.git(&["checkout", "."]);
    f.expect("restore", |s| !has_row(s, RowKind::Unstaged));
    f.settle();
    fs::write(f.dir.join("sub/b.txt"), "edited").unwrap();
    f.expect("edit", |s| has_row(s, RowKind::Unstaged));
}

#[test]
fn files_in_new_directories_are_watched_once_tracked() {
    let f = Fixture::new();
    commit(&f.dir, "new/deep/c.txt", "three");
    f.expect("commit", |s| s.rows.len() == 3);
    f.settle();
    fs::write(f.dir.join("new/deep/c.txt"), "edited").unwrap();
    f.expect("edit", |s| has_row(s, RowKind::Unstaged));
}

#[test]
fn nothing_happens_while_the_repository_is_idle() {
    let f = Fixture::new();
    // An edit makes `git status` want to rewrite the index, which is the
    // case most likely to cause an endless loop of refreshes.
    fs::write(f.dir.join("a.txt"), "edited").unwrap();
    f.expect("edit", |s| has_row(s, RowKind::Unstaged));
    f.settle();
    assert!(f.next(Duration::from_secs(3)).is_none(), "refreshed without a reason");

    // Neither reading nor untracked files are a reason.
    f.git(&["log", "--all"]);
    fs::write(f.dir.join("untracked.log"), "x").unwrap();
    assert!(f.next(Duration::from_secs(1)).is_none(), "refreshed for an irrelevant change");
}

#[test]
fn diffs_of_commits_and_local_changes() {
    let f = Fixture::new();
    let repo = Repo::discover(&f.dir).unwrap();
    let root = f.git(&["rev-parse", "HEAD~1"]);
    let text = repo.diff(&DiffTarget::Commit(root)).unwrap();
    assert!(text.contains("Author: Test") && text.contains("+one"), "{text}");

    fs::write(f.dir.join("a.txt"), "staged").unwrap();
    f.git(&["add", "."]);
    fs::write(f.dir.join("a.txt"), "unstaged").unwrap();
    assert!(repo.diff(&DiffTarget::Staged).unwrap().contains("+staged"));
    assert!(repo.diff(&DiffTarget::Unstaged).unwrap().contains("+unstaged"));
}

#[test]
fn finds_the_repository_from_anywhere() {
    let temp = TempDir::new().unwrap();
    let top = temp.path().canonicalize().unwrap();
    let work = top.join("work");
    git(&top, &["init", "-b", "main", "work"]);
    commit(&work, "sub/a.txt", "first");
    git(&work, &["worktree", "add", "-b", "side", "../linked"]);
    git(&top, &["clone", "--bare", "work", "bare.git"]);
    let git_dir = work.join(".git");

    // Git writes `C:/...` on Windows, and `canonicalize` `\\?\C:\...`: the
    // same directories, compared in the same form.
    let same = |path: PathBuf| path.canonicalize().unwrap();
    let found = |dir: &Path| {
        let repo = Repo::discover(dir).unwrap();
        (same(repo.root), same(repo.git_dir), same(repo.common_dir), repo.bare)
    };
    let in_work = (work.clone(), git_dir.clone(), git_dir.clone(), false);
    assert_eq!(found(&work), in_work);
    assert_eq!(found(&work.join("sub")), in_work, "from a subdirectory");
    assert_eq!(
        found(&git_dir),
        (git_dir.clone(), git_dir.clone(), git_dir.clone(), true),
        "from inside .git, where there is no working tree"
    );
    let bare = top.join("bare.git");
    assert_eq!(found(&bare), (bare.clone(), bare.clone(), bare.clone(), true));
    let linked = git_dir.join("worktrees").join("linked");
    assert_eq!(found(&top.join("linked")), (top.join("linked"), linked, git_dir, false));

    let error = Repo::discover(&top).unwrap_err().to_string();
    assert!(error.contains("not a git repository"), "{error}");
}
