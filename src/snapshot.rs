//! The finished list of rows, ready to be shown.

use std::collections::HashSet;
use std::sync::Arc;

use crate::git::{Commit, DiffTarget, Head, LocalChanges, Ref, Refs};
use crate::graph::{self, GraphRow, Node};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    Commit(Arc<Commit>),
    Unstaged,
    Staged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: RowKind,
    pub refs: Vec<Ref>,
    /// Whether this is the checked-out commit.
    pub is_head: bool,
    /// The checked-out branch, if it is one of `refs`.
    pub head_branch: Option<String>,
    pub graph: GraphRow,
}

impl Row {
    pub fn subject(&self) -> &str {
        match &self.kind {
            RowKind::Commit(commit) => &commit.subject,
            RowKind::Unstaged => "Local uncommitted changes, not checked in to index",
            RowKind::Staged => "Local changes checked in to index but not committed",
        }
    }

    /// Identifies the row across refreshes, whatever its position.
    pub fn target(&self) -> DiffTarget {
        match &self.kind {
            RowKind::Commit(commit) => DiffTarget::Commit(commit.id.clone()),
            RowKind::Unstaged => DiffTarget::Unstaged,
            RowKind::Staged => DiffTarget::Staged,
        }
    }

    /// `query` must be lowercase.
    pub fn matches(&self, query: &str) -> bool {
        let contains = |text: &str| text.to_lowercase().contains(query);
        match &self.kind {
            RowKind::Commit(c) => {
                c.id.starts_with(query)
                    || contains(&c.subject)
                    || contains(&c.author)
                    || contains(&c.email)
                    || self.refs.iter().any(|r| contains(&r.name))
            }
            _ => contains(self.subject()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    // `Arc` lets two snapshots and the UI share rows instead of copying them.
    pub rows: Vec<Arc<Row>>,
    pub head: Head,
}

impl Snapshot {
    pub fn build(commits: &[Arc<Commit>], refs: &Refs, changes: LocalChanges) -> Snapshot {
        let head = refs.head.commit.as_deref();

        // Local changes sit directly above the checked-out commit, as if they
        // were its children.
        let mut kinds = Vec::with_capacity(commits.len() + 2);
        let push_changes = |kinds: &mut Vec<RowKind>| {
            if changes.unstaged {
                kinds.push(RowKind::Unstaged);
            }
            if changes.staged {
                kinds.push(RowKind::Staged);
            }
        };
        if head.is_none() {
            push_changes(&mut kinds);
        }
        for commit in commits {
            if head == Some(commit.id.as_str()) {
                push_changes(&mut kinds);
            }
            kinds.push(RowKind::Commit(commit.clone()));
        }

        let head_parent: Vec<String> = head.iter().map(|id| id.to_string()).collect();
        let staged_parent = vec!["staged".to_string()];
        let nodes: Vec<Node> = kinds
            .iter()
            .map(|kind| match kind {
                RowKind::Commit(commit) => Node { id: &commit.id, parents: &commit.parents },
                RowKind::Staged => Node { id: "staged", parents: &head_parent },
                RowKind::Unstaged if changes.staged => {
                    Node { id: "unstaged", parents: &staged_parent }
                }
                RowKind::Unstaged => Node { id: "unstaged", parents: &head_parent },
            })
            .collect();
        let graph = graph::layout(&nodes);

        let rows = kinds
            .into_iter()
            .zip(graph)
            .map(|(kind, graph)| {
                let id = match &kind {
                    RowKind::Commit(commit) => Some(commit.id.as_str()),
                    _ => None,
                };
                let is_head = id.is_some() && id == head;
                let refs = id.and_then(|id| refs.by_commit.get(id)).cloned().unwrap_or_default();
                Arc::new(Row { kind, refs, is_head, head_branch: None, graph })
            })
            .collect::<Vec<_>>();
        let mut snapshot = Snapshot { rows, head: refs.head.clone() };
        if let Some(row) = snapshot.rows.iter_mut().find(|row| row.is_head) {
            Arc::make_mut(row).head_branch = refs.head.branch.clone();
        }
        snapshot
    }
}

/// The part of a list that has to be replaced to turn one list into another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub removed: usize,
    pub added: usize,
}

/// Finds the changed middle by skipping what both lists have in common at the
/// start and at the end. Returns `None` if the lists are equal.
pub fn difference<T: PartialEq>(old: &[T], new: &[T]) -> Option<Change> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[start..], &new[start..]);
    let end = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
    let change = Change { start, removed: old.len() - end, added: new.len() - end };
    (change.removed > 0 || change.added > 0).then_some(change)
}

/// Whether a change brings in commits that were not in the list before, as
/// opposed to moved labels, removed commits or uncommitted changes.
pub fn adds_commits(old: &[Arc<Row>], new: &[Arc<Row>], change: Change) -> bool {
    fn ids(rows: &[Arc<Row>]) -> impl Iterator<Item = &str> {
        rows.iter().filter_map(|row| match &row.kind {
            RowKind::Commit(commit) => Some(commit.id.as_str()),
            _ => None,
        })
    }
    let before: HashSet<&str> = ids(&old[change.start..change.start + change.removed]).collect();
    ids(&new[change.start..change.start + change.added]).any(|id| !before.contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(id: &str, parent: &str) -> Arc<Commit> {
        Arc::new(Commit {
            id: id.into(),
            parents: vec![parent.into()],
            author: String::new(),
            email: String::new(),
            date: String::new(),
            subject: String::new(),
        })
    }

    #[test]
    fn only_new_commits_count_as_added() {
        let snapshot = |commits: &[Arc<Commit>], head: &str, unstaged| {
            let head = Head { commit: Some(head.into()), branch: None };
            let refs = Refs { head, ..Refs::default() };
            Snapshot::build(commits, &refs, LocalChanges { unstaged, staged: false }).rows
        };
        let (a, b, c) = (commit("a", ""), commit("b", "a"), commit("c", "b"));
        let old = snapshot(&[b.clone(), a.clone()], "b", false);
        let adds = |new: Vec<Arc<Row>>| {
            adds_commits(&old, &new, difference(&old, &new).expect("something changed"))
        };
        assert!(adds(snapshot(&[c, b.clone(), a.clone()], "c", false)));
        assert!(!adds(snapshot(&[b.clone(), a.clone()], "b", true)), "uncommitted change");
        assert!(!adds(snapshot(&[b, a.clone()], "a", false)), "checkout");
        assert!(!adds(snapshot(&[a], "a", false)), "removed commit");
    }

    #[test]
    fn difference_finds_the_changed_middle() {
        let change = |start, removed, added| Some(Change { start, removed, added });
        assert_eq!(difference(&[1, 2], &[1, 2]), None);
        assert_eq!(difference(&[1, 2], &[0, 1, 2]), change(0, 0, 1));
        assert_eq!(difference(&[1, 2, 3], &[1, 9, 8, 3]), change(1, 1, 2));
        assert_eq!(difference(&[1, 2], &[]), change(0, 2, 0));
        // The common start and end must not overlap.
        assert_eq!(difference(&[1, 1], &[1, 1, 1]), change(2, 0, 1));
    }

    #[test]
    fn local_changes_are_placed_above_head() {
        let commits = [commit("newer", "head"), commit("head", "root")];
        let head = Head { commit: Some("head".into()), branch: None };
        let refs = Refs { head, ..Refs::default() };
        let changes = LocalChanges { staged: true, unstaged: true };
        let targets: Vec<DiffTarget> =
            Snapshot::build(&commits, &refs, changes).rows.iter().map(|r| r.target()).collect();
        assert_eq!(
            targets,
            [
                DiffTarget::Commit("newer".into()),
                DiffTarget::Unstaged,
                DiffTarget::Staged,
                DiffTarget::Commit("head".into()),
            ]
        );
    }
}
