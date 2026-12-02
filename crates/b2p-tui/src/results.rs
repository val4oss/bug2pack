//! State of the results screen: the Bugs found, their order and selection.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::HashMap;

use b2p_app::SearchHit;
use b2p_app::domain::{Bug, BugAnnotations, BugId};

use crate::input::TextInput;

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

/// The field the list is split by: a display operation that groups the
/// listed Bugs under headings. It is not a Group of the glossary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitBy {
    /// The tracker's native Status.
    Status,
    /// The priority level (`P2`, not `P2 - High`).
    Priority,
    /// The severity.
    Severity,
    /// The assignee.
    Assignee,
    /// The reporter.
    Reporter,
    /// Tags attached to the Bug.
    Tag,
    /// Package Links attached to the Bug.
    Package,
}

impl SplitBy {
    /// Every field, in the order `b` cycles through them.
    pub const ALL: [Self; 7] = [
        Self::Status,
        Self::Priority,
        Self::Severity,
        Self::Assignee,
        Self::Reporter,
        Self::Tag,
        Self::Package,
    ];

    /// The name shown in the list title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Status => "Status",
            Self::Priority => "Priority",
            Self::Severity => "Severity",
            Self::Assignee => "Assignee",
            Self::Reporter => "Reporter",
            Self::Tag => "Tag",
            Self::Package => "Package",
        }
    }

    /// The group a Bug belongs to; `None` when it has no value.
    fn key(
        self,
        bug: &Bug,
        annotations: &HashMap<BugId, BugAnnotations>,
    ) -> Option<String> {
        let value = match self {
            Self::Status => Some(bug.status.native().to_owned()),
            Self::Priority => bug
                .priority
                .as_deref()
                .map(|p| p.split(" - ").next().unwrap_or(p).trim().to_owned()),
            Self::Severity => {
                bug.severity.as_deref().map(str::trim).map(str::to_owned)
            }
            Self::Assignee => {
                bug.assignee.as_deref().map(str::trim).map(str::to_owned)
            }
            Self::Reporter => {
                bug.reporter.as_deref().map(str::trim).map(str::to_owned)
            }
            Self::Tag => annotations
                .get(&bug.id)
                .and_then(|a| a.tags.first())
                .map(|t| t.name().to_owned()),
            Self::Package => annotations
                .get(&bug.id)
                .and_then(|a| a.package_links.first())
                .map(|p| p.package.as_str().to_owned()),
        };
        value.filter(|v| !v.is_empty())
    }
}

/// A row of the list as drawn: a heading when the list is split, or a Bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayRow<'a> {
    /// The heading of a group of Bugs.
    Group {
        /// The value shared by the group, or `(none)`.
        label: String,
        /// How many Bugs the group holds.
        count: usize,
    },
    /// A Bug.
    Bug {
        /// The Bug and the Roles that matched.
        hit: &'a SearchHit,
        /// Whether it is the selected one.
        selected: bool,
    },
}

/// The Bugs of a finished search, with the filter, split, sort order and
/// selection.
#[derive(Debug, Clone)]
pub struct ResultsState {
    hits: Vec<SearchHit>,
    /// Indices into `hits` of the Bugs shown, in display order.
    order: Vec<usize>,
    /// Position of the selected Bug in `order`.
    selected: usize,
    sort: Sort,
    split: Option<SplitBy>,
    /// The filter text; the box is shown while `filtering`.
    filter: TextInput,
    /// Whether the filter box has the keyboard.
    pub filtering: bool,
    /// The panel that has the focus.
    pub focus: Panel,
    /// Whether the list panel is shown.
    pub show_list: bool,
    /// Whether the preview panel is shown.
    pub show_preview: bool,
    /// Whether the Role that matched is shown (email searches).
    pub show_roles: bool,
    /// First row shown in the list. Remembered by the view so that the list
    /// scrolls only when the selection leaves the screen.
    pub list_offset: Cell<usize>,
    /// First line shown in the preview; the view clamps it to the content.
    pub preview_scroll: Cell<u16>,
    /// Annotations for Bugs in the results list.
    pub annotations: HashMap<BugId, BugAnnotations>,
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
            split: None,
            filter: TextInput::new(),
            filtering: false,
            focus: Panel::List,
            show_list: true,
            show_preview: true,
            show_roles,
            list_offset: Cell::new(0),
            preview_scroll: Cell::new(0),
            annotations: HashMap::new(),
            hits,
        };
        state.rebuild();
        state
    }

    /// Update annotations and recompute grouping/order.
    pub fn set_annotations(
        &mut self,
        annotations: HashMap<BugId, BugAnnotations>,
    ) {
        self.annotations = annotations;
        self.rebuild();
    }

    /// How many Bugs are listed, after the filter.
    #[must_use]
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// How many Bugs the search found, before the filter.
    #[must_use]
    pub fn total(&self) -> usize {
        self.hits.len()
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

    /// The field the list is split by, if any.
    #[must_use]
    pub const fn split(&self) -> Option<SplitBy> {
        self.split
    }

    /// The filter text.
    #[must_use]
    pub fn filter_text(&self) -> &str {
        self.filter.text()
    }

    /// The filter box, to draw it and place the cursor.
    #[must_use]
    pub const fn filter_input(&self) -> &TextInput {
        &self.filter
    }

    /// The hits in display order.
    pub fn rows(&self) -> impl Iterator<Item = &SearchHit> {
        self.order.iter().map(|i| &self.hits[*i])
    }

    /// The rows as drawn: the Bugs, with a heading before each group when
    /// the list is split.
    #[must_use]
    pub fn display_rows(&self) -> Vec<DisplayRow<'_>> {
        let mut rows = Vec::with_capacity(self.order.len());
        let mut current: Option<Option<String>> = None;
        for (position, index) in self.order.iter().enumerate() {
            let hit = &self.hits[*index];
            if let Some(by) = self.split {
                let key = by.key(&hit.bug, &self.annotations);
                if current.as_ref() != Some(&key) {
                    let count = self.order[position..]
                        .iter()
                        .take_while(|j| {
                            by.key(&self.hits[**j].bug, &self.annotations)
                                == key
                        })
                        .count();
                    rows.push(DisplayRow::Group {
                        label: key.clone().unwrap_or_else(|| "(none)".into()),
                        count,
                    });
                    current = Some(key);
                }
            }
            rows.push(DisplayRow::Bug {
                hit,
                selected: position == self.selected,
            });
        }
        rows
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
        self.rebuild();
    }

    /// Reverse the order, keeping the selected Bug selected.
    pub fn reverse_sort(&mut self) {
        self.sort.descending = !self.sort.descending;
        self.rebuild();
    }

    /// Split by the next field; after the last one, stop splitting.
    pub fn cycle_split(&mut self) {
        self.split = match self.split {
            None => Some(SplitBy::ALL[0]),
            Some(by) => {
                let at = SplitBy::ALL.iter().position(|b| *b == by);
                at.and_then(|i| SplitBy::ALL.get(i + 1)).copied()
            }
        };
        self.rebuild();
    }

    /// Stop splitting the list, whatever the current field.
    pub fn clear_split(&mut self) {
        self.split = None;
        self.rebuild();
    }

    /// Edit the filter text; the list is filtered again at once.
    pub fn edit_filter(&mut self, edit: impl FnOnce(&mut TextInput)) {
        edit(&mut self.filter);
        self.rebuild();
    }

    /// Remove the filter and close its box.
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filtering = false;
        self.rebuild();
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

    /// Recompute which Bugs are listed and in which order, after a change of
    /// filter, split or sort. The selected Bug stays selected if it is still
    /// listed; otherwise the first one is.
    fn rebuild(&mut self) {
        let keep: Option<BugId> = self.selected_hit().map(|h| h.bug.id.clone());
        let words: Vec<String> = self
            .filter
            .text()
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let (sort, split, hits, annotations) =
            (self.sort, self.split, &self.hits, &self.annotations);

        let mut order: Vec<usize> = (0..hits.len())
            .filter(|i| matches(&hits[*i].bug, &words, annotations))
            .collect();
        order.sort_by(|a, b| {
            let (a, b) = (&hits[*a].bug, &hits[*b].bug);
            let group = match split {
                Some(by) => group_order(
                    &by.key(a, annotations),
                    &by.key(b, annotations),
                ),
                None => Ordering::Equal,
            };
            group.then_with(|| compare(sort, a, b))
        });
        self.order = order;

        self.selected = keep
            .as_ref()
            .and_then(|id| self.rows().position(|h| &h.bug.id == id))
            .unwrap_or(0);
        let now = self.selected_hit().map(|h| &h.bug.id);
        if now != keep.as_ref() {
            self.preview_scroll.set(0);
        }
        self.list_offset.set(0);
    }
}

/// Does the Bug match every word of the filter, in any of the fields shown
/// for it? Case is ignored.
fn matches(
    bug: &Bug,
    words: &[String],
    annotations: &HashMap<BugId, BugAnnotations>,
) -> bool {
    if words.is_empty() {
        return true;
    }
    let mut text =
        format!("{} {} {}", bug.id, bug.summary, bug.status.native());
    let optional = [
        &bug.resolution,
        &bug.priority,
        &bug.severity,
        &bug.assignee,
        &bug.reporter,
    ];
    for value in optional.into_iter().flatten() {
        text.push(' ');
        text.push_str(value);
    }
    for cve in &bug.cves {
        text.push(' ');
        text.push_str(&cve.to_string());
    }
    if let Some(ann) = annotations.get(&bug.id) {
        for tag in &ann.tags {
            text.push(' ');
            text.push_str(tag.name());
        }
    }
    let text = text.to_lowercase();
    words.iter().all(|word| text.contains(word.as_str()))
}

/// Order two groups by name; Bugs without a value come last.
fn group_order(a: &Option<String>, b: &Option<String>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => a.cmp(b),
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

    // --- filter and split ------------------------------------------------

    /// A hit with the fields the filter and the split look at.
    fn full(
        n: u64,
        summary: &str,
        status: &str,
        priority: Option<&str>,
        assignee: Option<&str>,
    ) -> SearchHit {
        let mut hit = hit(n, summary, Some(n));
        hit.bug.status = Status::new(status, Openness::Open);
        hit.bug.priority = priority.map(str::to_owned);
        hit.bug.assignee = assignee.map(str::to_owned);
        hit
    }

    fn bugs() -> ResultsState {
        ResultsState::new(vec![
            full(
                1,
                "curl: crash on upgrade",
                "NEW",
                Some("P3 - Medium"),
                Some("a@x.org"),
            ),
            full(
                2,
                "openssl: CVE fix",
                "IN_PROGRESS",
                Some("P1 - Urgent"),
                Some("b@x.org"),
            ),
            full(3, "curl: proxy overflow", "NEW", Some("P1 - Urgent"), None),
            full(4, "zypper: dup", "RESOLVED", None, Some("a@x.org")),
        ])
    }

    fn filtered(state: &mut ResultsState, text: &str) {
        state.edit_filter(|input| {
            input.clear();
            text.chars().for_each(|c| input.insert(c));
        });
    }

    #[test]
    fn the_filter_keeps_the_bugs_matching_every_word() {
        let mut s = bugs();
        filtered(&mut s, "curl");
        assert_eq!(ids(&s), [3, 1]);
        filtered(&mut s, "curl new");
        assert_eq!(ids(&s), [3, 1]);
        filtered(&mut s, "curl overflow");
        assert_eq!(ids(&s), [3]);
        filtered(&mut s, "zzz");
        assert!(s.is_empty() && s.selected_hit().is_none());
        assert_eq!((s.len(), s.total()), (0, 4));
    }

    #[test]
    fn the_filter_ignores_case_and_looks_in_every_shown_field() {
        let mut s = bugs();
        for (text, expected) in [
            ("CURL", vec![3, 1]),
            ("bsc#1000002", vec![]),
            ("bsc#2", vec![2]),
            ("in_progress", vec![2]),
            ("p1", vec![3, 2]),
            ("B@X.ORG", vec![2]),
            ("   ", vec![4, 3, 2, 1]),
        ] {
            filtered(&mut s, text);
            assert_eq!(ids(&s), expected, "{text:?}");
        }
    }

    #[test]
    fn clearing_the_filter_restores_every_bug() {
        let mut s = bugs();
        filtered(&mut s, "curl");
        s.filtering = true;
        s.clear_filter();
        assert!(!s.filtering && s.filter_text().is_empty());
        assert_eq!(ids(&s), [4, 3, 2, 1]);
    }

    #[test]
    fn the_selection_stays_on_its_bug_while_it_matches() {
        let mut s = bugs();
        s.bottom(); // bsc#1
        filtered(&mut s, "curl");
        assert_eq!(
            s.selected_hit().map(|h| h.bug.id.clone()),
            Some(BugId::Bugzilla(1))
        );
        assert_eq!(s.selected(), 1);
        // Filtered out: the first remaining Bug is selected, and the
        // preview starts from its top.
        s.preview_scroll.set(5);
        filtered(&mut s, "zypper");
        assert_eq!(ids(&s), [4]);
        assert_eq!(s.selected(), 0);
        assert_eq!(s.preview_scroll.get(), 0);
    }

    #[test]
    fn splitting_groups_the_bugs_and_keeps_the_sort_inside_a_group() {
        let mut s = bugs();
        s.cycle_split();
        assert_eq!(s.split(), Some(SplitBy::Status));
        // Groups by name: IN_PROGRESS, NEW, RESOLVED; most recent first.
        assert_eq!(ids(&s), [2, 3, 1, 4]);
        let labels: Vec<String> = s
            .display_rows()
            .iter()
            .map(|row| match row {
                DisplayRow::Group { label, count } => {
                    format!("[{label} {count}]")
                }
                DisplayRow::Bug { hit, .. } => hit.bug.summary.clone(),
            })
            .collect();
        assert_eq!(
            labels,
            [
                "[IN_PROGRESS 1]",
                "openssl: CVE fix",
                "[NEW 2]",
                "curl: proxy overflow",
                "curl: crash on upgrade",
                "[RESOLVED 1]",
                "zypper: dup",
            ]
        );
    }

    #[test]
    fn bugs_without_a_value_form_the_last_group() {
        let mut s = bugs();
        s.cycle_split(); // Status
        s.cycle_split(); // Priority
        assert_eq!(s.split(), Some(SplitBy::Priority));
        let heads: Vec<String> = s
            .display_rows()
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Group { label, count } => {
                    Some(format!("{label}:{count}"))
                }
                DisplayRow::Bug { .. } => None,
            })
            .collect();
        // Priority is split by level (P1), not by its full name.
        assert_eq!(heads, ["P1:2", "P3:1", "(none):1"]);
    }

    #[test]
    fn the_split_cycles_through_every_field_and_stops() {
        let mut s = bugs();
        for by in SplitBy::ALL {
            s.cycle_split();
            assert_eq!(s.split(), Some(by));
        }
        s.cycle_split();
        assert_eq!(s.split(), None);
        // Not split: no headings, one row per Bug.
        assert_eq!(s.display_rows().len(), 4);
    }

    #[test]
    fn splitting_by_tag_and_package() {
        let mut s = bugs();
        let mut anns = HashMap::new();
        let bug1 = BugId::Bugzilla(1);
        let tag = b2p_app::domain::Tag::new(bug1.clone(), "urgent").unwrap();
        anns.insert(
            bug1,
            BugAnnotations {
                tags: vec![tag],
                notes: Vec::new(),
                package_links: Vec::new(),
            },
        );
        s.set_annotations(anns);

        for _ in 0..6 {
            s.cycle_split();
        }
        assert_eq!(s.split(), Some(SplitBy::Tag));
        let heads: Vec<String> = s
            .display_rows()
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Group { label, count } => {
                    Some(format!("{label}:{count}"))
                }
                DisplayRow::Bug { .. } => None,
            })
            .collect();
        assert_eq!(heads, ["urgent:1", "(none):3"]);
    }

    #[test]
    fn clearing_the_split_works_from_any_field_and_restores_the_order() {
        let mut s = bugs();
        let plain = ids(&s);
        s.clear_split(); // nothing to clear: harmless
        assert_eq!(s.split(), None);
        for _ in 0..3 {
            s.cycle_split();
        }
        assert_eq!(s.split(), Some(SplitBy::Severity));
        s.clear_split();
        assert_eq!(s.split(), None);
        assert_eq!(ids(&s), plain);
        assert_eq!(s.display_rows().len(), plain.len());
        // Splitting again starts from the first field.
        s.cycle_split();
        assert_eq!(s.split(), Some(SplitBy::Status));
    }

    #[test]
    fn splitting_keeps_the_selected_bug() {
        let mut s = bugs();
        s.down(); // second in the default order: bsc#3
        let before = s.selected_hit().map(|h| h.bug.id.clone());
        s.cycle_split();
        assert_eq!(s.selected_hit().map(|h| h.bug.id.clone()), before);
        let rows = s.display_rows();
        let marked: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                matches!(r, DisplayRow::Bug { selected: true, .. })
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(marked.len(), 1);
    }

    #[test]
    fn filter_and_split_work_together_and_headings_follow_the_filter() {
        let mut s = bugs();
        s.cycle_split();
        filtered(&mut s, "curl");
        let rows = s.display_rows();
        assert_eq!(rows.len(), 3); // one heading (NEW) and two Bugs
        assert!(matches!(&rows[0], DisplayRow::Group { count: 2, .. }));
    }

    #[test]
    fn an_empty_list_has_no_rows_at_all() {
        let mut s = ResultsState::new(Vec::new());
        s.cycle_split();
        assert!(s.display_rows().is_empty());
        filtered(&mut s, "x");
    }
}
