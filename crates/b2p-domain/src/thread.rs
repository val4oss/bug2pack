//! [`Thread`]: Comments grouped by who they answer.

use std::collections::HashMap;

use crate::Comment;

/// A Comment placed in a Thread, with its nesting depth (root = 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadEntry<'a> {
    /// How many Replies deep this Comment is.
    pub depth: usize,
    /// The Comment itself, borrowed from the Bug.
    pub comment: &'a Comment,
}

/// A root Comment and all its direct and indirect Replies.
///
/// Computed from a Bug's Comments, never stored. Entries are in reading
/// order: each Comment is followed by its Replies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread<'a> {
    entries: Vec<ThreadEntry<'a>>,
}

impl<'a> Thread<'a> {
    /// The root Comment.
    #[must_use]
    pub fn root(&self) -> &'a Comment {
        // Invariant: `build_threads` never creates an empty Thread.
        self.entries[0].comment
    }

    /// Every Comment of the Thread in reading order, root first.
    #[must_use]
    pub fn entries(&self) -> &[ThreadEntry<'a>] {
        &self.entries
    }
}

/// Group `comments` (oldest first) into Threads, in order of their root.
///
/// A Reply whose target is missing, is itself, or comes later (which no real
/// tracker produces) is treated as a root, so malformed data never loops.
#[must_use]
pub fn build_threads(comments: &[Comment]) -> Vec<Thread<'_>> {
    // parent[i] = index of the Comment that comments[i] answers. The map
    // only holds earlier Comments, so a Reply can never point forward.
    let mut seen: HashMap<u32, usize> = HashMap::new();
    let parent: Vec<Option<usize>> = comments
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let found = c.replies_to.and_then(|t| seen.get(&t).copied());
            seen.entry(c.number).or_insert(i);
            found
        })
        .collect();

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); comments.len()];
    let mut roots = Vec::new();
    for (i, p) in parent.iter().enumerate() {
        match p {
            Some(p) => children[*p].push(i),
            None => roots.push(i),
        }
    }

    roots
        .into_iter()
        .map(|root| {
            // Depth-first walk with an explicit stack: no recursion, so a
            // very long chain of Replies cannot overflow the call stack.
            let mut entries = Vec::new();
            let mut stack = vec![(root, 0)];
            while let Some((i, depth)) = stack.pop() {
                entries.push(ThreadEntry {
                    depth,
                    comment: &comments[i],
                });
                for child in children[i].iter().rev() {
                    stack.push((*child, depth + 1));
                }
            }
            Thread { entries }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;

    fn comment(number: u32, replies_to: Option<u32>) -> Comment {
        Comment {
            number,
            author: "someone@example.com".into(),
            date: Timestamp::UNIX_EPOCH,
            text: String::new(),
            private: false,
            replies_to,
        }
    }

    fn shape(threads: &[Thread<'_>]) -> Vec<Vec<(usize, u32)>> {
        threads
            .iter()
            .map(|t| {
                t.entries()
                    .iter()
                    .map(|e| (e.depth, e.comment.number))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn no_comments_give_no_threads() {
        assert!(build_threads(&[]).is_empty());
    }

    #[test]
    fn replies_nest_under_their_target() {
        let c = [
            comment(0, None),
            comment(1, None),
            comment(2, Some(0)),
            comment(3, Some(2)),
            comment(4, Some(0)),
        ];
        let threads = build_threads(&c);
        assert_eq!(
            shape(&threads),
            vec![vec![(0, 0), (1, 2), (2, 3), (1, 4)], vec![(0, 1)]]
        );
        assert_eq!(threads[0].root().number, 0);
    }

    #[test]
    fn dangling_self_and_forward_replies_become_roots() {
        let c = [
            comment(0, Some(9)),
            comment(1, Some(1)),
            comment(2, Some(3)),
            comment(3, None),
        ];
        assert_eq!(
            shape(&build_threads(&c)),
            vec![vec![(0, 0)], vec![(0, 1)], vec![(0, 2)], vec![(0, 3)]]
        );
    }

    #[test]
    fn a_very_long_chain_does_not_overflow_the_stack() {
        let c: Vec<Comment> = (0..50_000u32)
            .map(|n| comment(n, n.checked_sub(1)))
            .collect();
        let threads = build_threads(&c);
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].entries().len(), 50_000);
    }
}
