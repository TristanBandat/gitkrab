//! Reads a repository by running the `git` command and parsing its output.
//!
//! Nothing in here modifies a repository.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

/// Diffs longer than this are cut off, so a huge commit can't freeze the UI.
pub const MAX_DIFF_BYTES: usize = 2 * 1024 * 1024;

/// Separates the fields of one commit. It is a control character that
/// practically never occurs in names or messages.
const FIELD_SEPARATOR: char = '\x1f';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// Local time, formatted as `2026-12-03 14:05:00`.
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefKind {
    Tag,
    Branch,
    Remote,
    /// Anything else, such as `refs/stash`.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    pub name: String,
    pub kind: RefKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    /// `None` in a repository without commits.
    pub commit: Option<String>,
    /// `None` when HEAD is detached.
    pub branch: Option<String>,
}

/// All names pointing into the history. Comparing two of these tells us
/// whether the history has to be read again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refs {
    pub head: Head,
    /// Commit ID -> the refs that point at it.
    pub by_commit: HashMap<String, Vec<Ref>>,
}

/// Whether tracked files differ from the index, and the index from HEAD.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalChanges {
    pub unstaged: bool,
    pub staged: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracked {
    pub files: HashSet<PathBuf>,
    pub dirs: HashSet<PathBuf>,
}

/// What the details pane should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffTarget {
    Commit(String),
    Unstaged,
    Staged,
}

/// The locations of one repository.
#[derive(Debug, Clone)]
pub struct Repo {
    /// Where git commands run: the top of the working tree, or the git
    /// directory itself for a bare repository.
    pub root: PathBuf,
    /// Holds HEAD and the index.
    pub git_dir: PathBuf,
    /// Holds the branches and tags. Differs from `git_dir` only in linked
    /// worktrees (`git worktree add`).
    pub common_dir: PathBuf,
    pub bare: bool,
}

impl Repo {
    /// Finds the repository that contains `path`.
    pub fn discover(path: &Path) -> Result<Repo> {
        // One git command, since each costs time at the start, on Windows a
        // lot of it. Outside a working tree, such as in a bare repository or
        // inside `.git`, the last question fails after the others were
        // answered: that is why it comes last.
        let args = [
            "rev-parse",
            "--path-format=absolute",
            "--git-dir",
            "--git-common-dir",
            // Asking from inside `.git` gives "false" too, which is why the
            // question is about the working tree and not about bareness.
            "--is-inside-work-tree",
            "--show-toplevel",
        ];
        let output = timed(&args, || command(path, &args).output()).context("cannot run git")?;
        let out = String::from_utf8_lossy(&output.stdout);
        let mut lines = out.lines();
        let (Some(git_dir), Some(common_dir), Some(in_work_tree)) =
            (lines.next(), lines.next(), lines.next())
        else {
            bail!("git rev-parse: {}", String::from_utf8_lossy(&output.stderr).trim());
        };
        let in_work_tree = in_work_tree == "true";
        let git_dir = PathBuf::from(git_dir);
        let root = match lines.next() {
            Some(top) if in_work_tree && output.status.success() => PathBuf::from(top),
            _ if in_work_tree => {
                bail!("git rev-parse: {}", String::from_utf8_lossy(&output.stderr).trim())
            }
            _ => git_dir.clone(),
        };
        Ok(Repo { root, git_dir, common_dir: PathBuf::from(common_dir), bare: !in_work_tree })
    }

    /// The directory name to show in the window title.
    pub fn name(&self) -> String {
        match self.root.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => self.root.display().to_string(),
        }
    }

    pub fn refs(&self) -> Result<Refs> {
        self.refs_with_head(self.head()?)
    }

    /// Like `refs`, with HEAD already known, such as from `local_state`.
    pub fn refs_with_head(&self, head: Head) -> Result<Refs> {
        // `%(*objectname)` is what an annotated tag points at; it is empty
        // for everything else.
        let out =
            self.git(&["for-each-ref", "--format=%(objectname)%1f%(*objectname)%1f%(refname)"])?;
        let mut refs = Refs { head, ..Refs::default() };
        for line in out.lines() {
            if let Some((commit, r)) = parse_ref(line) {
                refs.by_commit.entry(commit).or_default().push(r);
            }
        }
        for list in refs.by_commit.values_mut() {
            list.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
        }
        Ok(refs)
    }

    fn head(&self) -> Result<Head> {
        // Both commands exit with 1 and no output when there is no answer.
        let optional = |args: &[&str]| -> Result<Option<String>> {
            let output =
                timed(args, || command(&self.root, args).output()).context("cannot run git")?;
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Ok(if output.status.success() && !text.is_empty() { Some(text) } else { None })
        };
        Ok(Head {
            commit: optional(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?,
            branch: optional(&["symbolic-ref", "--quiet", "--short", "HEAD"])?,
        })
    }

    /// All commits reachable from any ref or HEAD, children before parents.
    pub fn commits(&self) -> Result<Vec<Commit>> {
        let out = self.git(&[
            "log",
            "--all",
            "--topo-order",
            "-z",
            "--no-color",
            "--no-show-signature",
            "--date=format-local:%Y-%m-%d %H:%M:%S",
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%ad%x1f%s",
        ])?;
        Ok(out.split('\0').filter_map(parse_commit).collect())
    }

    /// HEAD and the uncommitted changes. Both come from `git status`, which
    /// saves starting two more git commands for HEAD.
    pub fn local_state(&self) -> Result<(Head, LocalChanges)> {
        if self.bare {
            return Ok((self.head()?, LocalChanges::default()));
        }
        let out = self.git(&[
            "status",
            "--porcelain=v2",
            "--branch",
            // Counting the commits ahead of the upstream branch can be slow.
            "--no-ahead-behind",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=dirty",
        ])?;
        Ok(parse_status(&out))
    }

    /// The tracked files, and all directories that contain one.
    pub fn tracked(&self) -> Result<Tracked> {
        let mut tracked = Tracked::default();
        if self.bare {
            return Ok(tracked);
        }
        // Paths are raw bytes on Linux, so this must not go through `String`.
        let out = run_git_bytes(&self.root, &["ls-files", "-z"], usize::MAX)?;
        tracked.dirs.insert(self.root.clone());
        for file in out.split(|byte| *byte == 0).filter(|file| !file.is_empty()) {
            let file = self.root.join(bytes_to_path(file));
            // Add all parents up to the first one we already know.
            for dir in file.ancestors().skip(1) {
                if !tracked.dirs.insert(dir.to_path_buf()) {
                    break;
                }
            }
            tracked.files.insert(file);
        }
        Ok(tracked)
    }

    /// Where a shallow clone's history ends; `None` for a normal clone.
    pub fn shallow_boundary(&self) -> Option<Vec<u8>> {
        std::fs::read(self.common_dir.join("shallow")).ok()
    }

    /// Header, message and patch, as text for the details pane.
    pub fn diff(&self, target: &DiffTarget) -> Result<String> {
        // The prefixes are fixed because the user's configuration may change
        // them, and `patch.rs` relies on them.
        const COMMON: [&str; 7] = [
            "--no-color",
            "--no-ext-diff",
            "--patch",
            "--stat",
            "--find-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ];
        let mut args: Vec<&str> = Vec::new();
        match target {
            DiffTarget::Commit(id) => {
                args.extend(["show", "--cc", "--no-show-signature", "--decorate=no"]);
                args.push("--date=format-local:%Y-%m-%d %H:%M:%S");
                args.push(
                    "--format=Commit: %H%nParents: %P%nAuthor: %an <%ae>  %ad%n\
                     Committer: %cn <%ce>  %cd%n%n%w(0,4,4)%B",
                );
                args.extend(COMMON);
                args.push(id);
            }
            DiffTarget::Unstaged => {
                args.push("diff");
                args.extend(COMMON);
            }
            DiffTarget::Staged => {
                args.extend(["diff", "--cached"]);
                args.extend(COMMON);
            }
        }
        args.push("--");
        let mut bytes = run_git_bytes(&self.root, &args, MAX_DIFF_BYTES)?;
        let truncated = bytes.len() > MAX_DIFF_BYTES;
        bytes.truncate(MAX_DIFF_BYTES);
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if truncated {
            text.push_str("\n\n[Diff too large: the rest is not shown]\n");
        }
        Ok(text)
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        run_git(&self.root, args)
    }
}

fn parse_commit(record: &str) -> Option<Commit> {
    let mut fields = record.splitn(6, FIELD_SEPARATOR);
    Some(Commit {
        id: fields.next().filter(|id| !id.is_empty())?.to_string(),
        parents: fields.next()?.split_whitespace().map(str::to_string).collect(),
        author: fields.next()?.to_string(),
        email: fields.next()?.to_string(),
        date: fields.next()?.to_string(),
        subject: fields.next()?.to_string(),
    })
}

/// Returns the commit a ref points at, together with the ref.
fn parse_ref(line: &str) -> Option<(String, Ref)> {
    let mut fields = line.splitn(3, FIELD_SEPARATOR);
    let object = fields.next()?;
    let peeled = fields.next()?;
    let full_name = fields.next()?;

    let (kind, name) = if let Some(name) = full_name.strip_prefix("refs/heads/") {
        (RefKind::Branch, name)
    } else if let Some(name) = full_name.strip_prefix("refs/tags/") {
        (RefKind::Tag, name)
    } else if let Some(name) = full_name.strip_prefix("refs/remotes/") {
        // origin/HEAD only repeats the remote's default branch.
        if name.ends_with("/HEAD") {
            return None;
        }
        (RefKind::Remote, name)
    } else {
        (RefKind::Other, full_name.strip_prefix("refs/").unwrap_or(full_name))
    };
    let commit = if peeled.is_empty() { object } else { peeled };
    Some((commit.to_string(), Ref { name: name.to_string(), kind }))
}

/// Entries look like `1 .M ...`: the first letter is the index, the second
/// the working tree, and a dot means "unchanged".
fn parse_status(out: &str) -> (Head, LocalChanges) {
    let mut head = Head::default();
    let mut changes = LocalChanges::default();
    let mut entries = out.split('\0');
    while let Some(entry) = entries.next() {
        // Without commits it says "(initial)", and "(detached)" for a
        // detached HEAD: no branch name can contain parentheses and spaces
        // like that, nor be a commit ID.
        if let Some(commit) = entry.strip_prefix("# branch.oid ") {
            head.commit = (commit != "(initial)").then(|| commit.to_string());
            continue;
        }
        if let Some(branch) = entry.strip_prefix("# branch.head ") {
            head.branch = (branch != "(detached)").then(|| branch.to_string());
            continue;
        }
        let mut chars = entry.chars();
        match chars.next() {
            Some('1' | '2') => {
                chars.next(); // the space
                changes.staged |= chars.next() != Some('.');
                changes.unstaged |= chars.next() != Some('.');
                if entry.starts_with('2') {
                    entries.next(); // a rename is followed by its old path
                }
            }
            // Unmerged: a conflict that still has to be resolved.
            Some('u') => changes.unstaged = true,
            _ => {}
        }
    }
    (head, changes)
}

fn command<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        // Show non-ASCII file names as they are instead of as escape codes.
        .args(["-c", "core.quotePath=false"])
        .args(args)
        // Without this, `git status` may rewrite the index. The watcher would
        // see that and refresh again, forever.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Otherwise a console window flashes up for every git command.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String> {
    let bytes = run_git_bytes(dir, args, usize::MAX)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Runs git and returns its output. Once there are more than `limit` bytes,
/// git is stopped and `limit + 1` bytes are returned.
fn run_git_bytes(dir: &Path, args: &[&str], limit: usize) -> Result<Vec<u8>> {
    timed(args, || run_git_bytes_untimed(dir, args, limit))
}

/// Runs `run`, which runs git, and with `GITKRAB_TIMING` says how long it took.
fn timed<T>(args: &[&str], run: impl FnOnce() -> T) -> T {
    if !crate::timing::enabled() {
        return run();
    }
    let started = std::time::Instant::now();
    let result = run();
    let took = started.elapsed().as_secs_f64() * 1000.0;
    crate::timing::mark(|| format!("git {} took {took:.1} ms", args.join(" ")));
    result
}

fn run_git_bytes_untimed(dir: &Path, args: &[&str], limit: usize) -> Result<Vec<u8>> {
    let mut child = command(dir, args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run git; is it installed?")?;
    let stdout = child.stdout.take().context("git has no output")?;
    let mut stderr = child.stderr.take().context("git has no error output")?;
    // Read errors on a second thread: if nobody emptied that pipe, git would
    // block once it is full, while we wait for the normal output.
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).trim().to_string()
    });

    let mut bytes = Vec::new();
    let read = stdout.take((limit as u64).saturating_add(1)).read_to_end(&mut bytes);
    let cut_off = bytes.len() > limit;
    if cut_off || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    read.context("cannot read the output of git")?;
    if !status.success() && !cut_off {
        bail!("git {}: {}", args.first().unwrap_or(&""), errors);
    }
    Ok(bytes)
}

#[cfg(unix)]
fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_merge_commit() {
        let commit = parse_commit("aaa\x1fbbb ccc\x1fAda\x1fada@x\x1f2026-01-01\x1fMerge").unwrap();
        assert_eq!(commit.id, "aaa");
        assert_eq!(commit.parents, ["bbb", "ccc"]);
        assert_eq!(commit.subject, "Merge");
    }

    #[test]
    fn skips_the_empty_record_at_the_end() {
        assert_eq!(parse_commit(""), None);
    }

    #[test]
    fn annotated_tags_use_the_commit_not_the_tag_object() {
        let (commit, r) = parse_ref("tagobj\x1fcommit\x1frefs/tags/v1").unwrap();
        assert_eq!(commit, "commit");
        assert_eq!(r, Ref { name: "v1".into(), kind: RefKind::Tag });
    }

    #[test]
    fn status_tells_staged_from_unstaged() {
        let status = |text| {
            let (_, c) = parse_status(text);
            (c.staged, c.unstaged)
        };
        assert_eq!(status(""), (false, false));
        assert_eq!(status("1 .M N... 1 1 1 a b file\0"), (false, true));
        assert_eq!(status("1 M. N... 1 1 1 a b file\0"), (true, false));
        // The old name of a renamed file must not be read as an entry.
        assert_eq!(status("2 R. N... 1 1 1 a b R100 new\x001 .M old\0"), (true, false));
    }

    #[test]
    fn status_tells_where_head_is() {
        let head = |text| parse_status(text).0;
        let on_main = head("# branch.oid abc123\0# branch.head main\0# branch.ab +0 -0\0");
        assert_eq!(on_main.commit.as_deref(), Some("abc123"));
        assert_eq!(on_main.branch.as_deref(), Some("main"));
        let detached =
            head("# branch.oid abc123\0# branch.head (detached)\x001 .M N... 1 1 1 a b f\0");
        assert_eq!(detached, Head { commit: Some("abc123".into()), branch: None });
        let empty = head("# branch.oid (initial)\0# branch.head main\0");
        assert_eq!(empty, Head { commit: None, branch: Some("main".into()) });
    }
}
