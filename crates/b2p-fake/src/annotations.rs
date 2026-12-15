use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use b2p_app::{AnnotationStore, AppError};
use b2p_domain::{BugAnnotations, BugId, Note, Package, PackageLink, Tag};
use jiff::Timestamp;

#[derive(Debug, Default)]
struct State {
    tags: Vec<Tag>,
    notes: Vec<Note>,
    links: Vec<PackageLink>,
    /// Packages the Maintainer tracks although no Bug links them.
    tracked: Vec<Package>,
    /// Each distinct query with the time it was last used.
    searches: Vec<(String, Timestamp)>,
}

/// An [`AnnotationStore`] kept in memory. Nothing is ever removed except by
/// an explicit `remove_*` or `delete_*` call.
#[derive(Debug, Default)]
pub struct InMemoryAnnotationStore {
    state: Mutex<State>,
}

impl InMemoryAnnotationStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AnnotationStore for InMemoryAnnotationStore {
    async fn tags(&self, bug: &BugId) -> Result<Vec<Tag>, AppError> {
        let state = crate::lock(&self.state);
        Ok(state
            .tags
            .iter()
            .filter(|t| t.bug_id() == bug)
            .cloned()
            .collect())
    }

    async fn add_tag(&self, tag: &Tag) -> Result<(), AppError> {
        let mut state = crate::lock(&self.state);
        if !state.tags.contains(tag) {
            state.tags.push(tag.clone());
        }
        Ok(())
    }

    async fn remove_tag(
        &self,
        bug: &BugId,
        name: &str,
    ) -> Result<(), AppError> {
        let name = name.to_lowercase();
        crate::lock(&self.state)
            .tags
            .retain(|t| !(t.bug_id() == bug && t.name() == name));
        Ok(())
    }

    async fn notes(&self, bug: &BugId) -> Result<Vec<Note>, AppError> {
        let state = crate::lock(&self.state);
        let mut notes: Vec<Note> = state
            .notes
            .iter()
            .filter(|n| n.bug_id() == bug)
            .cloned()
            .collect();
        notes.sort_by_key(Note::created);
        Ok(notes)
    }

    async fn save_note(&self, note: &Note) -> Result<(), AppError> {
        let mut state = crate::lock(&self.state);
        let same = |n: &Note| {
            n.bug_id() == note.bug_id() && n.created() == note.created()
        };
        match state.notes.iter_mut().find(|n| same(n)) {
            Some(existing) => *existing = note.clone(),
            None => state.notes.push(note.clone()),
        }
        Ok(())
    }

    async fn delete_note(
        &self,
        bug: &BugId,
        created: Timestamp,
    ) -> Result<(), AppError> {
        crate::lock(&self.state)
            .notes
            .retain(|n| !(n.bug_id() == bug && n.created() == created));
        Ok(())
    }

    async fn package_links(
        &self,
        bug: &BugId,
    ) -> Result<Vec<PackageLink>, AppError> {
        let state = crate::lock(&self.state);
        Ok(state
            .links
            .iter()
            .filter(|l| &l.bug_id == bug)
            .cloned()
            .collect())
    }

    async fn add_package_link(
        &self,
        link: &PackageLink,
    ) -> Result<(), AppError> {
        let mut state = crate::lock(&self.state);
        let exists = state
            .links
            .iter()
            .any(|l| l.bug_id == link.bug_id && l.package == link.package);
        if !exists {
            state.links.push(link.clone());
        }
        Ok(())
    }

    async fn remove_package_link(
        &self,
        bug: &BugId,
        package: &Package,
    ) -> Result<(), AppError> {
        crate::lock(&self.state)
            .links
            .retain(|l| !(&l.bug_id == bug && &l.package == package));
        Ok(())
    }

    async fn tracked_packages(&self) -> Result<Vec<Package>, AppError> {
        let mut tracked = crate::lock(&self.state).tracked.clone();
        tracked.sort();
        Ok(tracked)
    }

    async fn add_tracked_package(
        &self,
        package: &Package,
    ) -> Result<(), AppError> {
        let mut state = crate::lock(&self.state);
        if !state.tracked.contains(package) {
            state.tracked.push(package.clone());
        }
        Ok(())
    }

    async fn remove_tracked_package(
        &self,
        package: &Package,
    ) -> Result<(), AppError> {
        crate::lock(&self.state).tracked.retain(|p| p != package);
        Ok(())
    }

    async fn annotated_bugs(&self) -> Result<Vec<BugId>, AppError> {
        let state = crate::lock(&self.state);
        let mut bugs: Vec<BugId> = state
            .tags
            .iter()
            .map(|t| t.bug_id().clone())
            .chain(state.notes.iter().map(|n| n.bug_id().clone()))
            .chain(state.links.iter().map(|l| l.bug_id.clone()))
            .collect();
        bugs.sort();
        bugs.dedup();
        Ok(bugs)
    }

    async fn all_annotations(
        &self,
    ) -> Result<HashMap<BugId, BugAnnotations>, AppError> {
        let state = crate::lock(&self.state);
        let mut map: HashMap<BugId, BugAnnotations> = HashMap::new();
        for tag in &state.tags {
            map.entry(tag.bug_id().clone())
                .or_default()
                .tags
                .push(tag.clone());
        }
        for note in &state.notes {
            map.entry(note.bug_id().clone())
                .or_default()
                .notes
                .push(note.clone());
        }
        for link in &state.links {
            map.entry(link.bug_id.clone())
                .or_default()
                .package_links
                .push(link.clone());
        }
        for ann in map.values_mut() {
            ann.notes.sort_by_key(|n| n.created());
        }
        Ok(map)
    }

    async fn recent_searches(
        &self,
        limit: usize,
    ) -> Result<Vec<String>, AppError> {
        let state = crate::lock(&self.state);
        let mut searches: Vec<&(String, Timestamp)> =
            state.searches.iter().collect();
        searches.sort_by_key(|s| std::cmp::Reverse(s.1));
        Ok(searches
            .into_iter()
            .take(limit)
            .map(|(q, _)| q.clone())
            .collect())
    }

    async fn record_search(
        &self,
        query: &str,
        at: Timestamp,
    ) -> Result<(), AppError> {
        let mut state = crate::lock(&self.state);
        state.searches.retain(|(q, _)| q != query);
        state.searches.push((query.to_owned(), at));
        Ok(())
    }
}
