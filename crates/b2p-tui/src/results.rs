//! State of the results screen: the Bugs found, their order and selection.

use std::cell::Cell;
use std::cmp::Ordering;

use b2p_app::SearchHit;
use b2p_app::domain::{Bug, BugId};

/// A column of the list, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    /// The Bug ID.
    Id,
    /// The priority.
    Priority,
    /// The severity.
    Severity,
    /// The tracker's native Status.
    Status,
    /// The summary.
    Summary,
    /// The date of the last change.
    Updated,
}

impl Column {
    /// Every column, in the order `s` cycles through them.
    pub const ALL: [Self; 6] = [
        Self::Updated,
        Self::Id,
        Self::Priority,
        Self::Severity,
        Self::Status,
        Self::Summary,
    ];

    /// The column header.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Id => "Bug",
            Self::Priority => "P",
            Self::Severity => "Sev",
            Self::Status => "Status",
            Self::Summary => "Summary",
            Self::Updated => "Updated",
        }
    }

    fn next(self) -> Self {
        let at = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// How the list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    /// The column sorted on.
    pub column: Column,
    /// Largest first (most recent first for dates).
    pub descending: bool,
}

impl Default for Sort {
    /// Last updated, most recent first.
    fn default() -> Self {
        Self {
            column: Column::Updated,
            descending: true,
        }
    }
}

/// The panel that has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// The list of Bugs.
    List,
    /// The preview of the selected Bug.
    Preview,
}

/// The Bugs of a finished search, with the sort order and the selection.
#[derive(Debug, Clone)]
pub struct ResultsState {
    hits: Vec<SearchHit>,
    /// Indices into `hits`, in display order.
    order: Vec<usize>,
    /// Position of the selected Bug in `order`.
    selected: usize,
    sort: Sort,
    /// The panel that has the focus.
    pub focus: Panel,
    /// Whether the Role that matched is shown (email searches).
    pub show_roles: bool,
    /// First row shown in the list. Remembered by the view so that the list
    /// scrolls only when the selection leaves the screen.
    pub list_offset: Cell<usize>,
    /// First line shown in the preview; the view clamps it to the content.
    pub preview_scroll: Cell<u16>,
}

impl ResultsState {
    /// Results for `hits`, sorted by default (last updated first), with the
    /// first Bug selected.
    #[must_use]
    pub fn new(hits: Vec<SearchHit>) -> Self {
        let show_roles = hits.iter().any(|h| !h.roles.is_empty());
        let mut state = Self {
            order: Vec::new(),
            selected: 0,
            sort: Sort::default(),
            focus: Panel::List,
            show_roles,
            list_offset: Cell::new(0),
            preview_scroll: Cell::new(0),
            hits,
        };
        state.resort();
        state
    }

    /// How many Bugs are listed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Is the list empty?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The current sort.
    #[must_use]
    pub const fn sort(&self) -> Sort {
        self.sort
    }

    /// The hits in display order.
    pub fn rows(&self) -> impl Iterator<Item = &SearchHit> {
        self.order.iter().map(|i| &self.hits[*i])
    }

    /// Position of the selected row.
    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    /// The selected hit, if the list is not empty.
    #[must_use]
    pub fn selected_hit(&self) -> Option<&SearchHit> {
        self.order.get(self.selected).map(|i| &self.hits[*i])
    }

    /// Select the next row; `false` if already on the last one.
    pub fn down(&mut self) -> bool {
        self.select(self.selected.saturating_add(1))
    }

    /// Select the previous row; `false` if already on the first one.
    pub fn up(&mut self) -> bool {
        self.select(self.selected.saturating_sub(1))
    }

    /// Select the first row.
    pub fn top(&mut self) -> bool {
        self.select(0)
    }

    /// Select the last row.
    pub fn bottom(&mut self) -> bool {
        self.select(self.order.len().saturating_sub(1))
    }

    /// Sort on the next column, keeping the selected Bug selected.
    pub fn sort_next_column(&mut self) {
        self.sort.column = self.sort.column.next();
        self.resort();
    }

    /// Reverse the order, keeping the selected Bug selected.
    pub fn reverse_sort(&mut self) {
        self.sort.descending = !self.sort.descending;
        self.resort();
    }

    /// Move the selection to `row` (clamped); `true` if it changed.
    fn select(&mut self, row: usize) -> bool {
        let row = row.min(self.order.len().saturating_sub(1));
        let changed = row != self.selected;
        self.selected = row;
        if changed {
            self.preview_scroll.set(0);
        }
        changed
    }

    fn resort(&mut self) {
        let keep: Option<BugId> = self.selected_hit().map(|h| h.bug.id.clone());
        let sort = self.sort;
        let hits = &self.hits;
        let mut order: Vec<usize> = (0..hits.len()).collect();
        order.sort_by(|a, b| compare(sort, &hits[*a].bug, &hits[*b].bug));
        self.order = order;
        self.selected = keep
            .and_then(|id| self.rows().position(|h| h.bug.id == id))
            .unwrap_or(0);
    }
}

/// Order two Bugs by `sort`. A missing value is always last, whatever the
/// direction; ties are broken by Bug ID so the order is deterministic.
fn compare(sort: Sort, a: &Bug, b: &Bug) -> Ordering {
    fn by<T: Ord>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
        match (a, b) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) if descending => b.cmp(&a),
            (Some(a), Some(b)) => a.cmp(&b),
        }
    }
    let d = sort.descending;
    let primary = match sort.column {
        Column::Id => by(Some(&a.id), Some(&b.id), d),
        Column::Priority => by(a.priority.as_deref(), b.priority.as_deref(), d),
        Column::Severity => by(a.severity.as_deref(), b.severity.as_deref(), d),
        Column::Status => {
            by(Some(a.status.native()), Some(b.status.native()), d)
        }
        Column::Summary => by(
            Some(a.summary.to_lowercase()),
            Some(b.summary.to_lowercase()),
            d,
        ),
        Column::Updated => by(a.updated, b.updated, d),
    };
    primary.then_with(|| a.id.cmp(&b.id))
}

#[cfg(test)]
mod tests {
    use b2p_app::domain::{Openness, Role, Status};

    use super::*;

    /// A hit for `bsc#n` updated `day` days after the epoch (None: never).
    fn hit(n: u64, summary: &str, day: Option<u64>) -> SearchHit {
        let mut bug = Bug::new(
            BugId::Bugzilla(n),
            summary,
            Status::new("NEW", Openness::Open),
        );
        bug.updated = day.map(|d| {
            let secs = std::time::Duration::from_secs(d * 86_400);
            bug_timestamp(secs)
        });
        SearchHit {
            bug,
            roles: Vec::new(),
        }
    }

    fn bug_timestamp(after_epoch: std::time::Duration) -> jiff::Timestamp {
        jiff::Timestamp::UNIX_EPOCH + after_epoch
    }

    fn ids(state: &ResultsState) -> Vec<u64> {
        state
            .rows()
            .map(|h| match h.bug.id {
                BugId::Bugzilla(n) => n,
                _ => 0,
            })
            .collect()
    }

    fn sample() -> ResultsState {
        ResultsState::new(vec![
            hit(1, "banana", Some(10)),
            hit(2, "Apple", Some(30)),
            hit(3, "cherry", None),
            hit(4, "date", Some(20)),
        ])
    }

    #[test]
    fn the_default_order_is_last_updated_first_missing_last() {
        assert_eq!(ids(&sample()), [2, 4, 1, 3]);
    }

    #[test]
    fn each_column_sorts() {
        let mut s = sample();
        let mut order_for = |column: Column, descending: bool| {
            while s.sort().column != column {
                s.sort_next_column();
            }
            while s.sort().descending != descending {
                s.reverse_sort();
            }
            ids(&s)
        };
        assert_eq!(order_for(Column::Id, false), [1, 2, 3, 4]);
        assert_eq!(order_for(Column::Id, true), [4, 3, 2, 1]);
        // Case-insensitive: Apple, banana, cherry, date.
        assert_eq!(order_for(Column::Summary, false), [2, 1, 3, 4]);
        assert_eq!(order_for(Column::Updated, false), [1, 4, 2, 3]);
        // No Bug has a priority: the order falls back to the Bug ID.
        assert_eq!(order_for(Column::Priority, true), [1, 2, 3, 4]);
    }

    #[test]
    fn reversing_keeps_a_missing_value_last() {
        let mut s = sample();
        s.reverse_sort();
        assert_eq!(ids(&s), [1, 4, 2, 3]);
    }

    #[test]
    fn sort_cycles_through_every_column_and_back() {
        let mut s = sample();
        let start = s.sort().column;
        for _ in 0..Column::ALL.len() {
            s.sort_next_column();
        }
        assert_eq!(s.sort().column, start);
    }

    #[test]
    fn the_selection_follows_the_bug_when_the_sort_changes() {
        let mut s = sample();
        s.down(); // bsc#4
        assert_eq!(
            s.selected_hit().map(|h| h.bug.id.clone()),
            Some(BugId::Bugzilla(4))
        );
        s.reverse_sort();
        assert_eq!(
            s.selected_hit().map(|h| h.bug.id.clone()),
            Some(BugId::Bugzilla(4))
        );
        assert_eq!(s.selected(), 1);
    }

    #[test]
    fn moving_is_clamped_and_reports_changes() {
        let mut s = sample();
        assert!(!s.up());
        assert!(s.down() && s.down() && s.down());
        assert!(!s.down());
        assert_eq!(s.selected(), 3);
        assert!(s.top() && !s.top());
        assert!(s.bottom() && !s.bottom());
    }

    #[test]
    fn an_empty_list_is_safe() {
        let mut s = ResultsState::new(Vec::new());
        assert!(s.is_empty() && s.selected_hit().is_none());
        assert!(!s.down() && !s.up() && !s.top() && !s.bottom());
        s.sort_next_column();
        s.reverse_sort();
    }

    #[test]
    fn roles_are_shown_when_any_hit_has_one() {
        assert!(!sample().show_roles);
        let mut with_role = hit(1, "x", None);
        with_role.roles = vec![Role::Assignee];
        assert!(ResultsState::new(vec![with_role]).show_roles);
    }

    #[test]
    fn changing_the_selection_resets_the_preview_scroll() {
        let mut s = sample();
        s.preview_scroll.set(7);
        s.down();
        assert_eq!(s.preview_scroll.get(), 0);
    }
}
