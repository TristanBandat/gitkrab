//! Decides where the dots and lines of the commit graph go.
//!
//! The graph consists of vertical *lanes*. Going from the newest commit to the
//! oldest, every lane remembers which commit it is waiting for: the parent of
//! some commit further up. When that commit's row comes, all lanes waiting
//! for it end in its dot, and new lanes start towards its own parents.

use std::collections::HashMap;

/// One commit, as far as the layout is concerned.
#[derive(Debug, Clone, Copy)]
pub struct Node<'a> {
    pub id: &'a str,
    pub parents: &'a [String],
}

/// Which part of a row a line covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// From the top edge to the bottom edge, past the dot.
    Through,
    /// From the top edge into the dot.
    Into,
    /// From the dot to the bottom edge.
    OutOf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub part: Part,
    /// The lane at the row's edge. The other end is the dot, if there is one.
    pub lane: u16,
    /// An arbitrary number; the UI maps it to one of its colours.
    pub color: u8,
}

/// Everything needed to draw one row, independent of all other rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphRow {
    pub lane: u16,
    pub lines: Vec<Line>,
}

impl GraphRow {
    /// How many lanes this row is wide.
    pub fn width(&self) -> u16 {
        self.lines.iter().map(|line| line.lane).fold(self.lane, u16::max) + 1
    }
}

#[derive(Clone, Copy)]
struct Lane {
    /// Row of the commit this lane leads to.
    target: usize,
    color: u8,
}

/// Computes one row per node. Children must come before their parents.
pub fn layout(nodes: &[Node]) -> Vec<GraphRow> {
    // Comparing row numbers is much faster than comparing 40-character IDs.
    let row_of: HashMap<&str, usize> =
        nodes.iter().enumerate().map(|(row, node)| (node.id, row)).collect();
    let parents: Vec<Vec<usize>> = nodes
        .iter()
        .enumerate()
        .map(|(row, node)| {
            let mut rows: Vec<usize> = Vec::with_capacity(node.parents.len());
            for parent in node.parents {
                // A shallow clone lacks some parents; those get no line.
                if let Some(&parent) = row_of.get(parent.as_str())
                    && parent > row
                    && !rows.contains(&parent)
                {
                    rows.push(parent);
                }
            }
            rows
        })
        .collect();
    let colors = pick_colors(nodes, &parents);

    let mut lanes: Vec<Option<Lane>> = Vec::new();
    let mut rows = Vec::with_capacity(nodes.len());
    for (row, parents) in parents.iter().enumerate() {
        let waiting = lanes.iter().position(|lane| lane.is_some_and(|l| l.target == row));
        let own = waiting.unwrap_or_else(|| free_lane(&mut lanes));

        let mut lines = Vec::new();
        for (index, slot) in lanes.iter_mut().enumerate() {
            if let Some(lane) = *slot {
                let part = if lane.target == row { Part::Into } else { Part::Through };
                lines.push(Line { part, lane: index as u16, color: lane.color });
                if part == Part::Into {
                    *slot = None;
                }
            }
        }

        for (nth, &parent) in parents.iter().enumerate() {
            let (index, color) = if nth == 0 {
                // The first parent continues straight down.
                lanes[own] = Some(Lane { target: parent, color: colors[row] });
                (own, colors[row])
            } else if let Some((index, lane)) = find_lane(&lanes, parent) {
                // A merge joins a line that already leads to the parent.
                (index, lane.color)
            } else {
                let index = free_lane(&mut lanes);
                lanes[index] = Some(Lane { target: parent, color: colors[parent] });
                (index, colors[parent])
            };
            lines.push(Line { part: Part::OutOf, lane: index as u16, color });
        }
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        rows.push(GraphRow { lane: own as u16, lines });
    }
    rows
}

fn find_lane(lanes: &[Option<Lane>], target: usize) -> Option<(usize, Lane)> {
    lanes
        .iter()
        .enumerate()
        .filter_map(|(index, lane)| lane.map(|lane| (index, lane)))
        .find(|(_, lane)| lane.target == target)
}

/// The leftmost empty lane, adding one if all are taken.
fn free_lane(lanes: &mut Vec<Option<Lane>>) -> usize {
    lanes.iter().position(Option::is_none).unwrap_or_else(|| {
        lanes.push(None);
        lanes.len() - 1
    })
}

/// Gives each chain of first parents one colour.
///
/// This goes from the oldest commit to the newest, so that a new commit takes
/// over the colour of its parent. Going the other way, every new commit could
/// recolour the entire history below it.
fn pick_colors(nodes: &[Node], parents: &[Vec<usize>]) -> Vec<u8> {
    let mut colors = vec![0; nodes.len()];
    let mut continued = vec![false; nodes.len()];
    for row in (0..nodes.len()).rev() {
        colors[row] = match parents[row].first() {
            Some(&parent) if !continued[parent] => {
                continued[parent] = true;
                colors[parent]
            }
            _ => nodes[row].id.bytes().fold(0, |sum: u8, b| sum.wrapping_mul(31).wrapping_add(b)),
        };
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a history from `("id", "parent parent")` pairs, checks that the
    /// drawn lines connect exactly the right commits, and returns the rows.
    fn check(history: &[(&str, &str)]) -> Vec<GraphRow> {
        let parents: Vec<Vec<String>> = history
            .iter()
            .map(|(_, parents)| parents.split_whitespace().map(str::to_string).collect())
            .collect();
        let nodes: Vec<Node> =
            history.iter().zip(&parents).map(|((id, _), parents)| Node { id, parents }).collect();
        let rows = layout(&nodes);

        for (start, row) in rows.iter().enumerate() {
            // Follow each line leaving this dot until it enters another one.
            let mut reached: Vec<&str> = Vec::new();
            for line in row.lines.iter().filter(|line| line.part == Part::OutOf) {
                let end = (start + 1..rows.len())
                    .find(|&below| {
                        let next = rows[below]
                            .lines
                            .iter()
                            .find(|l| l.lane == line.lane && l.part != Part::OutOf)
                            .expect("a line ends in empty space");
                        next.part == Part::Into
                    })
                    .expect("a line runs off the bottom");
                reached.push(nodes[end].id);
            }
            let known = |id: &&str| nodes.iter().any(|node| node.id == *id);
            let mut expected: Vec<&str> =
                nodes[start].parents.iter().map(String::as_str).filter(known).collect();
            reached.sort();
            expected.sort();
            assert_eq!(reached, expected, "parents of {}", nodes[start].id);
        }
        rows
    }

    fn lanes(rows: &[GraphRow]) -> Vec<u16> {
        rows.iter().map(|row| row.lane).collect()
    }

    #[test]
    fn empty_history() {
        assert!(check(&[]).is_empty());
    }

    #[test]
    fn linear_history_stays_in_one_lane() {
        let rows = check(&[("c", "b"), ("b", "a"), ("a", "")]);
        assert_eq!(lanes(&rows), [0, 0, 0]);
    }

    #[test]
    fn two_branches_meet_at_their_common_parent() {
        let rows = check(&[("x", "a"), ("y", "a"), ("a", "")]);
        assert_eq!(lanes(&rows), [0, 1, 0]);
        assert_eq!(rows[2].width(), 2);
    }

    #[test]
    fn merge_opens_a_second_lane() {
        let rows = check(&[("m", "a b"), ("b", "r"), ("a", "r"), ("r", "")]);
        assert_eq!(lanes(&rows), [0, 1, 0, 0]);
    }

    #[test]
    fn merge_reuses_a_lane_leading_to_the_same_parent() {
        check(&[("x", "b"), ("m", "a b"), ("b", "a"), ("a", "")]);
    }

    #[test]
    fn octopus_merge() {
        let rows =
            check(&[("m", "a b c d"), ("d", "r"), ("c", "r"), ("b", "r"), ("a", "r"), ("r", "")]);
        assert_eq!(rows[0].width(), 4);
    }

    #[test]
    fn unrelated_roots_reuse_the_lane() {
        let rows = check(&[("b", "a"), ("a", ""), ("y", "x"), ("x", "")]);
        assert_eq!(lanes(&rows), [0, 0, 0, 0]);
    }

    #[test]
    fn missing_parents_of_a_shallow_clone_are_ignored() {
        check(&[("b", "a"), ("a", "not-there")]);
    }

    #[test]
    fn criss_cross_merges() {
        check(&[
            ("m1", "a b"),
            ("m2", "b a"),
            ("a", "p q"),
            ("b", "q p"),
            ("p", "r"),
            ("q", "r"),
            ("r", ""),
        ]);
    }

    #[test]
    fn a_new_commit_does_not_change_the_rows_below() {
        let old = [("m", "a b"), ("b", "r"), ("a", "r"), ("r", "")];
        let mut new = vec![("n", "m")];
        new.extend(old);
        // Only the old top row changes: a line now enters it from above.
        assert_eq!(check(&new)[2..], check(&old)[1..]);
    }

    #[test]
    fn random_histories() {
        // A simple random number generator, so that failures are repeatable.
        let mut state: u32 = 1;
        let mut random = |limit: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as usize % limit
        };
        for _ in 0..200 {
            let history: Vec<(String, String)> = (0..40)
                .map(|row| {
                    let mut parents: Vec<usize> =
                        (0..random(4)).map(|_| row + 1 + random(8)).collect();
                    parents.sort();
                    parents.dedup();
                    let parents: Vec<String> = parents.iter().map(usize::to_string).collect();
                    (row.to_string(), parents.join(" "))
                })
                .collect();
            let history: Vec<(&str, &str)> =
                history.iter().map(|(id, parents)| (id.as_str(), parents.as_str())).collect();
            check(&history);
        }
    }
}
