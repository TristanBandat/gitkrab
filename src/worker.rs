//! The background thread that keeps the snapshot up to date.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::git::{Commit, LocalChanges, Refs, Repo};
use crate::snapshot::Snapshot;
use crate::watcher::RepoWatcher;

/// Refresh once nothing has happened for this long...
const QUIET: Duration = Duration::from_millis(200);
/// ...but during constant activity, such as a long rebase, at least this often.
const MAX_WAIT: Duration = Duration::from_secs(1);
/// How often to look for changes when they can't be watched.
const POLL: Duration = Duration::from_secs(2);

/// What the worker thread can receive.
pub enum Message {
    File(notify::Result<notify::Event>),
    /// The user pressed F5.
    Reload,
    Stop,
}

/// What the worker thread sends after every refresh.
#[derive(Debug, Clone)]
pub struct Update {
    /// The same `Arc` as before if nothing in the list changed. Even then the
    /// contents of uncommitted changes may be different.
    pub snapshot: Arc<Snapshot>,
    /// A problem the user should know about.
    pub warning: Option<String>,
}

/// Controls the worker thread. Dropping it ends the thread.
pub struct Worker {
    sender: Sender<Message>,
}

impl Worker {
    pub fn start(repo: Repo) -> (Worker, async_channel::Receiver<Update>) {
        let (sender, messages) = mpsc::channel();
        let (updates, receiver) = async_channel::unbounded();
        let for_watcher = sender.clone();
        thread::spawn(move || State::new(repo, for_watcher).run(messages, updates));
        (Worker { sender }, receiver)
    }

    /// Reads everything again, even if nothing seems to have changed.
    pub fn reload(&self) {
        let _ = self.sender.send(Message::Reload);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Stop);
    }
}

/// Everything the history depends on: if this is equal, so is the history.
type HistoryKey = (Refs, Option<Vec<u8>>);

struct State {
    repo: Repo,
    watcher: Option<RepoWatcher>,
    watch_problem: Option<String>,
    /// Whether the watched directories must be updated before refreshing.
    rescan: bool,
    key: Option<HistoryKey>,
    commits: Vec<Arc<Commit>>,
    changes: LocalChanges,
    snapshot: Arc<Snapshot>,
}

impl State {
    fn new(repo: Repo, sender: Sender<Message>) -> State {
        let (watcher, watch_problem) = match RepoWatcher::new(&repo, sender) {
            Ok(watcher) => (Some(watcher), None),
            Err(error) => (None, Some(describe_watch_error(&error))),
        };
        State {
            repo,
            watcher,
            watch_problem,
            rescan: true,
            key: None,
            commits: Vec::new(),
            changes: LocalChanges::default(),
            snapshot: Arc::default(),
        }
    }

    fn run(mut self, messages: Receiver<Message>, updates: async_channel::Sender<Update>) {
        // At the start, show the history first and only then set up the
        // watches, which takes another git command and, in a big repository,
        // a while. The refresh right after that sees anything that changed
        // in between.
        let mut starting = true;
        loop {
            let problem = self.refresh(!starting).err().map(|error| format!("{error:#}"));
            let failed = problem.is_some();
            let update = Update {
                snapshot: self.snapshot.clone(),
                warning: problem.or_else(|| self.watch_problem.clone()),
            };
            if updates.send_blocking(update).is_err() {
                return; // the window is gone
            }
            if std::mem::take(&mut starting) {
                continue;
            }
            let poll = failed || self.watch_problem.is_some();
            if !self.wait_for_change(&messages, poll) {
                return;
            }
        }
    }

    /// Blocks until it is time to refresh. Returns false to stop the thread.
    ///
    /// Whatever happens *during* a refresh queues up in the channel and leads
    /// to one more refresh afterwards.
    fn wait_for_change(&mut self, messages: &Receiver<Message>, poll: bool) -> bool {
        let mut first: Option<Instant> = None;
        let poll_at = poll.then(|| Instant::now() + POLL);
        let mut quiet_at = None;
        loop {
            let deadline = match first {
                Some(first) => quiet_at.map(|quiet: Instant| quiet.min(first + MAX_WAIT)),
                None => poll_at,
            };
            let message = match deadline {
                Some(deadline) => {
                    messages.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                }
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match message {
                Ok(Message::File(event)) => {
                    if self.is_relevant(event) {
                        let now = Instant::now();
                        first.get_or_insert(now);
                        quiet_at = Some(now + QUIET);
                    }
                    // With a flood of events the timeout above never fires.
                    if first.is_some_and(|first| first.elapsed() >= MAX_WAIT) {
                        return true;
                    }
                }
                Ok(Message::Reload) => {
                    self.key = None;
                    self.rescan = true;
                    return true;
                }
                Err(RecvTimeoutError::Timeout) => return true,
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    }

    fn is_relevant(&mut self, event: notify::Result<notify::Event>) -> bool {
        match (event, &mut self.watcher) {
            (Ok(event), Some(watcher)) => {
                let relevance = watcher.relevance(&event);
                self.rescan |= relevance.rescan;
                relevance.refresh
            }
            (Ok(_), None) => false,
            (Err(error), _) => {
                self.watch_problem = Some(describe_watch_error(&error));
                true
            }
        }
    }

    fn refresh(&mut self, watch: bool) -> Result<()> {
        // Set up the watches before reading: a change in between is then seen
        // twice, which is harmless, instead of not at all.
        if watch
            && self.rescan
            && let Some(watcher) = &mut self.watcher
        {
            let result = watcher.set_tracked(self.repo.tracked()?);
            self.watch_problem = result.err().map(|error| describe_watch_error(&error));
            self.rescan = false;
        }

        let (head, changes) = self.repo.local_state()?;
        let key = (self.repo.refs_with_head(head)?, self.repo.shallow_boundary());
        let history_changed = self.key.as_ref() != Some(&key);
        if history_changed {
            self.commits = self.repo.commits()?.into_iter().map(Arc::new).collect();
        }
        if history_changed || changes != self.changes {
            let snapshot = Snapshot::build(&self.commits, &key.0, changes);
            if snapshot != *self.snapshot {
                self.snapshot = Arc::new(snapshot);
            }
        }
        self.key = Some(key);
        self.changes = changes;
        Ok(())
    }
}

fn describe_watch_error(error: &notify::Error) -> String {
    let reason = match error.kind {
        notify::ErrorKind::MaxFilesWatch => {
            "the system's limit for watched directories is reached \
             (fs.inotify.max_user_watches)"
                .to_string()
        }
        _ => error.to_string(),
    };
    format!("Cannot watch for changes, checking every 2 seconds instead: {reason}")
}
