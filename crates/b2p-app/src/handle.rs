//! [`AppHandle`]: the boundary between the TUI and the use cases.
//!
//! The TUI sends [`Command`]s and receives [`Event`]s over channels, so it
//! never awaits I/O and its event loop never blocks.

use std::sync::Arc;

use b2p_domain::{
    Bug, BugAnnotations, BugId, BugUpdate, Candidate, Codestream, Group, Note,
    Openness, Package, PackageLink, Role, SavedSearch, Status, Tag, Tracker,
};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::{
    AnnotationStore, AppError, Approval, DraftStore, EmailCheck, GetBug,
    GroupStore, NoDraftStore, NoGroupStore, PackageDetails, PackageInfo,
    PackageVersion, SearchBugs, SearchHit, SearchOutcome, TrackerRegistry,
    UpdateBug, UpdateOutcome,
};

/// Identifies a request; echoed in its [`Event`] so the TUI can ignore the
/// answer to a request it has since replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(pub u64);

/// A Group with the matching candidate Bugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupBugs {
    /// The Group.
    pub group: Group,
    /// Bugs matching the Group's rule and source criteria.
    pub hits: Vec<SearchHit>,
}

/// What the TUI asks the application to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Run the search box input.
    Search {
        /// Request identifier.
        id: RequestId,
        /// The text typed by the Maintainer.
        input: String,
        /// Whether to bypass any cache.
        bypass_cache: bool,
        /// Query string to record in recent searches upon success.
        record_as: Option<String>,
    },
    /// Run a structured query directly (for example from a Saved Search).
    SearchQuery {
        /// Request identifier.
        id: RequestId,
        /// The query to execute.
        query: b2p_domain::SearchQuery,
        /// Whether to bypass any cache.
        bypass_cache: bool,
        /// Query string to record in recent searches upon success.
        record_as: Option<String>,
    },
    /// Fetch one Bug (for example to open it from the list).
    OpenBug {
        /// Request identifier.
        id: RequestId,
        /// The Bug to fetch.
        bug_id: BugId,
        /// Whether to bypass any cache.
        bypass_cache: bool,
    },
    /// Load recent searches.
    LoadRecentSearches {
        /// Request identifier.
        id: RequestId,
        /// Maximum number of searches to load.
        limit: usize,
    },
    /// Add a Tag to a Bug.
    AddTag {
        /// Request identifier.
        id: RequestId,
        /// The Tag to add.
        tag: Tag,
    },
    /// Remove a Tag from a Bug.
    RemoveTag {
        /// Request identifier.
        id: RequestId,
        /// The Bug to remove the Tag from.
        bug_id: BugId,
        /// The name of the Tag to remove.
        name: String,
    },
    /// Save a Note on a Bug.
    SaveNote {
        /// Request identifier.
        id: RequestId,
        /// The Note to save.
        note: Note,
    },
    /// Delete a Note on a Bug.
    DeleteNote {
        /// Request identifier.
        id: RequestId,
        /// The Bug the Note belongs to.
        bug_id: BugId,
        /// Creation timestamp identifying the Note.
        created: jiff::Timestamp,
    },
    /// Add a Package Link on a Bug.
    AddPackageLink {
        /// Request identifier.
        id: RequestId,
        /// The Package Link to add.
        link: PackageLink,
    },
    /// Remove a Package Link from a Bug.
    RemovePackageLink {
        /// Request identifier.
        id: RequestId,
        /// The Bug to unlink.
        bug_id: BugId,
        /// The Package to unlink.
        package: Package,
    },
    /// Load all Annotations on a Bug.
    LoadAnnotations {
        /// Request identifier.
        id: RequestId,
        /// The Bug whose Annotations to load.
        bug_id: BugId,
    },
    /// Populate groups from saved searches and annotated bugs.
    PopulateGroups {
        /// Request identifier.
        id: RequestId,
        /// The groups to populate.
        groups: Vec<Group>,
        /// Available saved searches.
        saved_searches: Vec<SavedSearch>,
        /// Whether to bypass cache.
        bypass_cache: bool,
    },
    /// Load all Annotations in the store.
    LoadAllAnnotations {
        /// Request identifier.
        id: RequestId,
    },
    /// Ask the Bug Tracker whether the emails an update writes are known.
    CheckEmails {
        /// Request identifier.
        id: RequestId,
        /// The update.
        update: Box<BugUpdate>,
    },
    /// Ask the Bug Tracker of a Bug whether some emails are known, while
    /// the Maintainer fills a field holding people.
    CheckPeople {
        /// Request identifier.
        id: RequestId,
        /// The Bug being updated; its prefix names the Bug Tracker.
        bug_id: BugId,
        /// The emails to check.
        emails: Vec<String>,
    },
    /// Write an update the Maintainer has confirmed.
    SubmitUpdate {
        /// Request identifier.
        id: RequestId,
        /// The update.
        update: Box<BugUpdate>,
        /// The Bug as it was when editing started.
        base: Box<Bug>,
        /// The Maintainer's go-ahead.
        approval: Approval,
    },
    /// Keep the update being written.
    SaveDraft {
        /// Request identifier.
        id: RequestId,
        /// The draft.
        draft: Box<BugUpdate>,
    },
    /// Look for the draft of a Bug.
    LoadDraft {
        /// Request identifier.
        id: RequestId,
        /// The Bug.
        bug_id: BugId,
    },
    /// Throw the draft of a Bug away.
    DiscardDraft {
        /// Request identifier.
        id: RequestId,
        /// The Bug.
        bug_id: BugId,
    },
    /// Save groups to config file.
    SaveGroups {
        /// Request identifier.
        id: RequestId,
        /// The groups to save.
        groups: Vec<Group>,
    },
    /// Read information about a Package in a Codestream.
    LoadPackageInfo {
        /// Request identifier.
        id: RequestId,
        /// The Package to read.
        package: Package,
        /// The Codestream to read from.
        codestream: Codestream,
        /// Whether to bypass any cache.
        bypass_cache: bool,
    },
    /// Read only the version of a Package in a Codestream.
    LoadPackageVersion {
        /// Request identifier.
        id: RequestId,
        /// The Package to read.
        package: Package,
        /// The Codestream to read from.
        codestream: Codestream,
        /// Whether to bypass any cache.
        bypass_cache: bool,
    },
    /// Read the details (builds, changelog, requests) of a Package in a
    /// Codestream.
    LoadPackageDetails {
        /// Request identifier.
        id: RequestId,
        /// The Package to read.
        package: Package,
        /// The Codestream to read from.
        codestream: Codestream,
        /// Whether to bypass any cache.
        bypass_cache: bool,
    },
}

impl Command {
    /// Read a Package in a Codestream.
    #[must_use]
    pub const fn load_package_info(
        id: RequestId,
        package: Package,
        codestream: Codestream,
    ) -> Self {
        Self::LoadPackageInfo {
            id,
            package,
            codestream,
            bypass_cache: false,
        }
    }

    /// Read a Package in a Codestream, bypassing any cache.
    #[must_use]
    pub const fn load_package_info_fresh(
        id: RequestId,
        package: Package,
        codestream: Codestream,
    ) -> Self {
        Self::LoadPackageInfo {
            id,
            package,
            codestream,
            bypass_cache: true,
        }
    }

    /// Read only the version of a Package in a Codestream.
    #[must_use]
    pub const fn load_package_version(
        id: RequestId,
        package: Package,
        codestream: Codestream,
    ) -> Self {
        Self::LoadPackageVersion {
            id,
            package,
            codestream,
            bypass_cache: false,
        }
    }

    /// Read only the version of a Package in a Codestream, bypassing cache.
    #[must_use]
    pub const fn load_package_version_fresh(
        id: RequestId,
        package: Package,
        codestream: Codestream,
    ) -> Self {
        Self::LoadPackageVersion {
            id,
            package,
            codestream,
            bypass_cache: true,
        }
    }

    /// Read details of a Package in a Codestream.
    #[must_use]
    pub const fn load_package_details(
        id: RequestId,
        package: Package,
        codestream: Codestream,
    ) -> Self {
        Self::LoadPackageDetails {
            id,
            package,
            codestream,
            bypass_cache: false,
        }
    }

    /// Read details of a Package in a Codestream, bypassing cache.
    #[must_use]
    pub const fn load_package_details_fresh(
        id: RequestId,
        package: Package,
        codestream: Codestream,
    ) -> Self {
        Self::LoadPackageDetails {
            id,
            package,
            codestream,
            bypass_cache: true,
        }
    }
    /// Build a standard [`Command::Search`].
    #[must_use]
    pub fn search(id: RequestId, input: String) -> Self {
        let record = input.clone();
        Self::Search {
            id,
            input,
            bypass_cache: false,
            record_as: Some(record),
        }
    }

    /// Build a [`Command::Search`] that bypasses any cache.
    #[must_use]
    pub const fn search_fresh(id: RequestId, input: String) -> Self {
        Self::Search {
            id,
            input,
            bypass_cache: true,
            record_as: None,
        }
    }

    /// Build a standard [`Command::SearchQuery`].
    #[must_use]
    pub const fn search_query(
        id: RequestId,
        query: b2p_domain::SearchQuery,
    ) -> Self {
        Self::SearchQuery {
            id,
            query,
            bypass_cache: false,
            record_as: None,
        }
    }

    /// Build a [`Command::SearchQuery`] that bypasses any cache.
    #[must_use]
    pub const fn search_query_fresh(
        id: RequestId,
        query: b2p_domain::SearchQuery,
    ) -> Self {
        Self::SearchQuery {
            id,
            query,
            bypass_cache: true,
            record_as: None,
        }
    }

    /// Attach a specific query string to record upon search success.
    #[must_use]
    pub fn with_record(mut self, record: impl Into<String>) -> Self {
        let rec = Some(record.into());
        match &mut self {
            Self::Search { record_as, .. }
            | Self::SearchQuery { record_as, .. } => {
                *record_as = rec;
            }
            _ => {}
        }
        self
    }

    /// Build a standard [`Command::OpenBug`].
    #[must_use]
    pub const fn open_bug(id: RequestId, bug_id: BugId) -> Self {
        Self::OpenBug {
            id,
            bug_id,
            bypass_cache: false,
        }
    }

    /// Build a [`Command::OpenBug`] that bypasses any cache.
    #[must_use]
    pub const fn open_bug_fresh(id: RequestId, bug_id: BugId) -> Self {
        Self::OpenBug {
            id,
            bug_id,
            bypass_cache: true,
        }
    }

    /// Build a [`Command::LoadRecentSearches`].
    #[must_use]
    pub const fn load_recent_searches(id: RequestId, limit: usize) -> Self {
        Self::LoadRecentSearches { id, limit }
    }
}

/// What the application tells the TUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A [`Command::Search`] or [`Command::SearchQuery`] finished.
    SearchDone {
        /// Request identifier of the command.
        id: RequestId,
        /// Its outcome.
        result: Result<SearchOutcome, AppError>,
    },
    /// A [`Command::OpenBug`] finished.
    BugLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Bug, or why it could not be fetched.
        result: Result<Box<Bug>, AppError>,
    },
    /// A [`Command::LoadRecentSearches`] finished.
    RecentSearchesLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The recent search queries loaded.
        result: Result<Vec<String>, AppError>,
    },
    /// A [`Command::AddTag`] finished.
    TagAdded {
        /// Request identifier of the command.
        id: RequestId,
        /// Added Tag.
        result: Result<Tag, AppError>,
    },
    /// A [`Command::RemoveTag`] finished.
    TagRemoved {
        /// Request identifier of the command.
        id: RequestId,
        /// Bug ID the Tag was removed from.
        bug_id: BugId,
        /// Name of the Tag removed.
        name: String,
        /// Removal result.
        result: Result<(), AppError>,
    },
    /// A [`Command::SaveNote`] finished.
    NoteSaved {
        /// Request identifier of the command.
        id: RequestId,
        /// Saved Note.
        result: Result<Note, AppError>,
    },
    /// A [`Command::DeleteNote`] finished.
    NoteDeleted {
        /// Request identifier of the command.
        id: RequestId,
        /// Bug ID whose Note was deleted.
        bug_id: BugId,
        /// Creation timestamp identifying the Note.
        created: jiff::Timestamp,
        /// Deletion result.
        result: Result<(), AppError>,
    },
    /// A [`Command::AddPackageLink`] finished.
    PackageLinkAdded {
        /// Request identifier of the command.
        id: RequestId,
        /// Added Package Link.
        result: Result<PackageLink, AppError>,
    },
    /// A [`Command::RemovePackageLink`] finished.
    PackageLinkRemoved {
        /// Request identifier of the command.
        id: RequestId,
        /// Bug ID unlinked.
        bug_id: BugId,
        /// Package unlinked.
        package: Package,
        /// Unlink result.
        result: Result<(), AppError>,
    },
    /// A [`Command::LoadAnnotations`] finished.
    AnnotationsLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Bug whose annotations were loaded.
        bug_id: BugId,
        /// Loaded annotations.
        result: Result<BugAnnotations, AppError>,
    },
    /// A [`Command::PopulateGroups`] finished.
    GroupsPopulated {
        /// Request identifier of the command.
        id: RequestId,
        /// Loaded groups and their matching bugs.
        result: Result<Vec<GroupBugs>, AppError>,
    },
    /// A [`Command::LoadAllAnnotations`] finished.
    AllAnnotationsLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// All annotations in the store.
        result:
            Result<std::collections::HashMap<BugId, BugAnnotations>, AppError>,
    },
    /// A [`Command::CheckEmails`] finished.
    EmailsChecked {
        /// Request identifier of the command.
        id: RequestId,
        /// What the Bug Tracker says about each email.
        result: Result<Vec<EmailCheck>, AppError>,
    },
    /// A [`Command::CheckPeople`] finished.
    PeopleChecked {
        /// Request identifier of the command.
        id: RequestId,
        /// What the Bug Tracker says about each email.
        result: Result<Vec<EmailCheck>, AppError>,
    },
    /// A [`Command::SubmitUpdate`] finished.
    UpdateSubmitted {
        /// Request identifier of the command.
        id: RequestId,
        /// How it ended.
        result: Result<UpdateOutcome, AppError>,
    },
    /// A [`Command::SaveDraft`] finished.
    DraftSaved {
        /// Request identifier of the command.
        id: RequestId,
        /// Save result.
        result: Result<(), AppError>,
    },
    /// A [`Command::LoadDraft`] finished.
    DraftLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Bug.
        bug_id: BugId,
        /// The draft, if there was one.
        result: Result<Option<Box<BugUpdate>>, AppError>,
    },
    /// A [`Command::DiscardDraft`] finished.
    DraftDiscarded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Bug.
        bug_id: BugId,
        /// Result.
        result: Result<(), AppError>,
    },
    /// A [`Command::SaveGroups`] finished.
    GroupsSaved {
        /// Request identifier of the command.
        id: RequestId,
        /// Save result.
        result: Result<(), AppError>,
    },
    /// A [`Command::LoadPackageInfo`] finished.
    PackageInfoLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Package requested.
        package: Package,
        /// The Codestream requested.
        codestream: Codestream,
        /// The result from the Build Service.
        result: Result<Box<PackageInfo>, AppError>,
    },
    /// A [`Command::LoadPackageVersion`] finished.
    PackageVersionLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Package requested.
        package: Package,
        /// The Codestream requested.
        codestream: Codestream,
        /// The result from the Build Service.
        result: Result<PackageVersion, AppError>,
    },
    /// A [`Command::LoadPackageDetails`] finished.
    PackageDetailsLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Package requested.
        package: Package,
        /// The Codestream requested.
        codestream: Codestream,
        /// The result from the Build Service.
        result: Result<Box<PackageDetails>, AppError>,
    },
}

/// The use cases the application runs.
#[derive(Clone)]
pub struct App {
    /// Fetch a Bug.
    pub get_bug: GetBug,
    /// Search by Bug ID, email or keywords.
    pub search: SearchBugs,
    /// Local annotations and recent searches.
    pub annotations: Arc<dyn AnnotationStore>,
    /// Where the Groups are saved.
    pub group_store: Arc<dyn GroupStore>,
    /// Write changes to Bugs.
    pub update: UpdateBug,
    /// Where the update being written is kept.
    pub drafts: Arc<dyn DraftStore>,
    /// Where the Build Services are registered.
    pub build_services: Arc<crate::BuildServiceRegistry>,
}

impl App {
    /// Build the use cases over one registry of Bug Trackers.
    /// `default_tracker` gives a meaning to a bare number in the search box.
    #[must_use]
    pub fn new(
        registry: Arc<TrackerRegistry>,
        annotations: Arc<dyn AnnotationStore>,
        default_tracker: Tracker,
    ) -> Self {
        Self {
            get_bug: GetBug::new(Arc::clone(&registry)),
            update: UpdateBug::new(Arc::clone(&registry)),
            drafts: Arc::new(NoDraftStore),
            search: SearchBugs::new(registry, default_tracker)
                .with_annotations(Arc::clone(&annotations)),
            annotations,
            group_store: Arc::new(NoGroupStore),
            build_services: Arc::new(crate::BuildServiceRegistry::new()),
        }
    }

    /// Set the registry of Build Services.
    #[must_use]
    pub fn with_build_services(
        mut self,
        registry: Arc<crate::BuildServiceRegistry>,
    ) -> Self {
        self.build_services = registry;
        self
    }

    /// Set where Groups are saved.
    #[must_use]
    pub fn with_group_store(mut self, store: Arc<dyn GroupStore>) -> Self {
        self.group_store = store;
        self
    }

    /// Set where drafts are kept.
    #[must_use]
    pub fn with_draft_store(mut self, store: Arc<dyn DraftStore>) -> Self {
        self.drafts = store;
        self
    }

    /// Run one command to completion and describe the result as an event.
    pub async fn handle(&self, command: Command) -> Event {
        match command {
            Command::Search {
                id,
                input,
                bypass_cache,
                record_as,
            } => {
                tracing::debug!(
                    id = id.0,
                    input = %input,
                    bypass = bypass_cache,
                    "AppHandle: Search command"
                );
                let result = if bypass_cache {
                    self.search.execute_fresh(&input).await
                } else {
                    self.search.execute(&input).await
                };
                if let (Ok(_), Some(rec)) = (&result, record_as) {
                    let _ = self
                        .annotations
                        .record_search(&rec, jiff::Timestamp::now())
                        .await;
                }
                Event::SearchDone { id, result }
            }
            Command::SearchQuery {
                id,
                query,
                bypass_cache,
                record_as,
            } => {
                tracing::debug!(
                    id = id.0,
                    query = ?query,
                    bypass = bypass_cache,
                    "AppHandle: SearchQuery command"
                );
                let result = if bypass_cache {
                    self.search.execute_query_fresh(&query).await
                } else {
                    self.search.execute_query(&query).await
                };
                if let (Ok(_), Some(rec)) = (&result, record_as) {
                    let _ = self
                        .annotations
                        .record_search(&rec, jiff::Timestamp::now())
                        .await;
                }
                Event::SearchDone { id, result }
            }
            Command::OpenBug {
                id,
                bug_id,
                bypass_cache,
            } => {
                tracing::debug!(
                    id = id.0,
                    bug_id = %bug_id,
                    bypass = bypass_cache,
                    "AppHandle: OpenBug command"
                );
                Event::BugLoaded {
                    id,
                    result: if bypass_cache {
                        self.get_bug.execute_fresh(&bug_id).await.map(Box::new)
                    } else {
                        self.get_bug.execute(&bug_id).await.map(Box::new)
                    },
                }
            }
            Command::LoadRecentSearches { id, limit } => {
                Event::RecentSearchesLoaded {
                    id,
                    result: self.annotations.recent_searches(limit).await,
                }
            }
            Command::AddTag { id, tag } => {
                let result = self.annotations.add_tag(&tag).await.map(|()| tag);
                Event::TagAdded { id, result }
            }
            Command::RemoveTag { id, bug_id, name } => {
                let result = self.annotations.remove_tag(&bug_id, &name).await;
                Event::TagRemoved {
                    id,
                    bug_id,
                    name,
                    result,
                }
            }
            Command::SaveNote { id, note } => {
                let result =
                    self.annotations.save_note(&note).await.map(|()| note);
                Event::NoteSaved { id, result }
            }
            Command::DeleteNote {
                id,
                bug_id,
                created,
            } => {
                let result =
                    self.annotations.delete_note(&bug_id, created).await;
                Event::NoteDeleted {
                    id,
                    bug_id,
                    created,
                    result,
                }
            }
            Command::AddPackageLink { id, link } => {
                let result = self
                    .annotations
                    .add_package_link(&link)
                    .await
                    .map(|()| link);
                Event::PackageLinkAdded { id, result }
            }
            Command::RemovePackageLink {
                id,
                bug_id,
                package,
            } => {
                let result = self
                    .annotations
                    .remove_package_link(&bug_id, &package)
                    .await;
                Event::PackageLinkRemoved {
                    id,
                    bug_id,
                    package,
                    result,
                }
            }
            Command::LoadAnnotations { id, bug_id } => {
                let result = self.annotations.annotations(&bug_id).await;
                Event::AnnotationsLoaded { id, bug_id, result }
            }
            Command::PopulateGroups {
                id,
                groups,
                saved_searches,
                bypass_cache,
            } => {
                let result = self
                    .populate_groups(&groups, &saved_searches, bypass_cache)
                    .await;
                Event::GroupsPopulated { id, result }
            }
            Command::LoadAllAnnotations { id } => {
                let result = self.annotations.all_annotations().await;
                Event::AllAnnotationsLoaded { id, result }
            }
            Command::CheckEmails { id, update } => {
                let result = self.update.check_emails(&update).await;
                Event::EmailsChecked { id, result }
            }
            Command::CheckPeople { id, bug_id, emails } => {
                let result = self.update.check_people(&bug_id, &emails).await;
                Event::PeopleChecked { id, result }
            }
            Command::SubmitUpdate {
                id,
                update,
                base,
                approval,
            } => {
                tracing::debug!(
                    id = id.0,
                    bug_id = %update.bug,
                    approval = ?approval,
                    "AppHandle: SubmitUpdate command"
                );
                let result = self.update.submit(&update, &base, approval).await;
                if matches!(result, Ok(UpdateOutcome::Done(_))) {
                    // Written: the draft has done its job. A failure to
                    // remove it must not hide that the write happened.
                    let _ = self.drafts.discard(&update.bug).await;
                }
                Event::UpdateSubmitted { id, result }
            }
            Command::SaveDraft { id, draft } => {
                tracing::debug!(
                    id = id.0,
                    bug_id = %draft.bug,
                    "AppHandle: SaveDraft command"
                );
                let result = self.drafts.save(&draft).await;
                Event::DraftSaved { id, result }
            }
            Command::LoadDraft { id, bug_id } => {
                tracing::debug!(
                    id = id.0,
                    bug_id = %bug_id,
                    "AppHandle: LoadDraft command"
                );
                let result = self
                    .drafts
                    .load(&bug_id)
                    .await
                    .map(|draft| draft.map(Box::new));
                Event::DraftLoaded { id, bug_id, result }
            }
            Command::DiscardDraft { id, bug_id } => {
                tracing::debug!(
                    id = id.0,
                    bug_id = %bug_id,
                    "AppHandle: DiscardDraft command"
                );
                let result = self.drafts.discard(&bug_id).await;
                Event::DraftDiscarded { id, bug_id, result }
            }
            Command::SaveGroups { id, groups } => {
                let result = self.group_store.save_groups(&groups).await;
                Event::GroupsSaved { id, result }
            }
            Command::LoadPackageInfo {
                id,
                package,
                codestream,
                bypass_cache,
            } => {
                tracing::debug!(
                    id = id.0,
                    package = %package,
                    codestream = ?codestream,
                    bypass = bypass_cache,
                    "AppHandle: LoadPackageInfo command"
                );
                let result = match self.build_services.get(&codestream.instance)
                {
                    Ok(service) => {
                        if bypass_cache {
                            service
                                .package_info_fresh(&package, &codestream)
                                .await
                                .map(Box::new)
                        } else {
                            service
                                .package_info(&package, &codestream)
                                .await
                                .map(Box::new)
                        }
                    }
                    Err(e) => Err(e),
                };
                Event::PackageInfoLoaded {
                    id,
                    package,
                    codestream,
                    result,
                }
            }
            Command::LoadPackageVersion {
                id,
                package,
                codestream,
                bypass_cache,
            } => {
                let result = match self.build_services.get(&codestream.instance)
                {
                    Ok(service) => {
                        if bypass_cache {
                            service
                                .package_version_fresh(&package, &codestream)
                                .await
                        } else {
                            service.package_version(&package, &codestream).await
                        }
                    }
                    Err(e) => Err(e),
                };
                Event::PackageVersionLoaded {
                    id,
                    package,
                    codestream,
                    result,
                }
            }
            Command::LoadPackageDetails {
                id,
                package,
                codestream,
                bypass_cache,
            } => {
                let result = match self.build_services.get(&codestream.instance)
                {
                    Ok(service) => {
                        if bypass_cache {
                            service
                                .package_details_fresh(&package, &codestream)
                                .await
                                .map(Box::new)
                        } else {
                            service
                                .package_details(&package, &codestream)
                                .await
                                .map(Box::new)
                        }
                    }
                    Err(e) => Err(e),
                };
                Event::PackageDetailsLoaded {
                    id,
                    package,
                    codestream,
                    result,
                }
            }
        }
    }

    async fn populate_groups(
        &self,
        groups: &[Group],
        saved_searches: &[SavedSearch],
        bypass_cache: bool,
    ) -> Result<Vec<GroupBugs>, AppError> {
        use std::collections::{HashMap, HashSet};

        let mut candidates: HashMap<BugId, (Bug, Vec<Role>, HashSet<String>)> =
            HashMap::new();

        tracing::debug!(
            groups_count = groups.len(),
            saved_count = saved_searches.len(),
            "AppHandle: populate_groups starting"
        );

        let needed_sources: Option<HashSet<String>> =
            if groups.iter().any(|g| g.from.is_none()) {
                None
            } else {
                let mut needed = HashSet::new();
                for g in groups {
                    if let Some(from) = &g.from {
                        for s in from {
                            needed.insert(s.to_lowercase());
                        }
                    }
                }
                Some(needed)
            };

        for saved in saved_searches {
            if let Some(needed) = &needed_sources
                && !needed.contains(&saved.name.to_lowercase())
            {
                tracing::debug!(
                    saved_name = %saved.name,
                    "AppHandle: skipping saved search not referenced by any \
                     group"
                );
                continue;
            }
            tracing::debug!(
                saved_name = %saved.name,
                query = ?saved.query,
                "AppHandle: running saved search for groups"
            );
            let outcome = if bypass_cache {
                self.search.execute_query_fresh(&saved.query).await
            } else {
                self.search.execute_query(&saved.query).await
            };
            match outcome {
                Ok(outcome) => {
                    let hits = match outcome {
                        SearchOutcome::Hits(h) => h.hits,
                        SearchOutcome::Bug(b) => vec![SearchHit {
                            bug: *b,
                            roles: Vec::new(),
                        }],
                    };
                    tracing::debug!(
                        saved_name = %saved.name,
                        hits_count = hits.len(),
                        "AppHandle: saved search returned hits"
                    );
                    for hit in hits {
                        let entry = candidates
                            .entry(hit.bug.id.clone())
                            .or_insert_with(|| {
                                (
                                    hit.bug.clone(),
                                    hit.roles.clone(),
                                    HashSet::new(),
                                )
                            });
                        entry.2.insert(saved.name.clone());
                        for role in hit.roles {
                            if !entry.1.contains(&role) {
                                entry.1.push(role);
                            }
                        }
                    }
                }
                Err(err) => {
                    tracing::warn!(
                        saved_name = %saved.name,
                        error = %err,
                        "AppHandle: saved search failed during group population"
                    );
                }
            }
        }

        let annotated_ids = self.annotations.annotated_bugs().await?;
        for id in annotated_ids {
            if let std::collections::hash_map::Entry::Vacant(e) =
                candidates.entry(id.clone())
            {
                let fetched = if bypass_cache {
                    self.get_bug.execute_fresh(&id).await
                } else {
                    self.get_bug.execute(&id).await
                };
                let bug = match fetched {
                    Ok(bug) => bug,
                    Err(_) => {
                        let mut b = Bug::new(
                            id,
                            "(unavailable)",
                            Status::new("UNKNOWN", Openness::Open),
                        );
                        b.stale = true;
                        b
                    }
                };
                e.insert((bug, Vec::new(), HashSet::new()));
            }
        }

        let mut group_hits: Vec<Vec<SearchHit>> =
            vec![Vec::new(); groups.len()];

        for (id, (bug, roles, sources)) in &candidates {
            let ann =
                self.annotations.annotations(id).await.unwrap_or_default();
            let packages: Vec<Package> = ann
                .package_links
                .iter()
                .map(|p| p.package.clone())
                .collect();
            let cand = Candidate {
                bug,
                tags: &ann.tags,
                packages: &packages,
            };

            for (i, group) in groups.iter().enumerate() {
                let source_allowed = !ann.is_empty()
                    || sources.iter().any(|s| group.accepts_source(s));
                let matches = group.matches(&cand);
                tracing::debug!(
                    group = %group.name,
                    bug_id = %id,
                    source_allowed = source_allowed,
                    matches = matches,
                    open = bug.status.is_open(),
                    status = bug.status.native(),
                    cves = ?bug.cves,
                    sources = ?sources,
                    "AppHandle: candidate evaluated for group"
                );
                if source_allowed && matches {
                    group_hits[i].push(SearchHit {
                        bug: bug.clone(),
                        roles: roles.clone(),
                    });
                }
            }
        }

        let mut result = Vec::new();
        for (i, group) in groups.iter().enumerate() {
            tracing::info!(
                group = %group.name,
                hits_count = group_hits[i].len(),
                "AppHandle: group populated"
            );
            result.push(GroupBugs {
                group: group.clone(),
                hits: group_hits[i].clone(),
            });
        }
        Ok(result)
    }
}

/// Why a command could not be queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SendError {
    /// Too many commands are waiting; try again shortly.
    #[error("the application is busy")]
    Busy,
    /// The application task has stopped.
    #[error("the application has stopped")]
    Stopped,
}

const COMMAND_CAPACITY: usize = 128;
const EVENT_CAPACITY: usize = 256;

/// The TUI's side of the channels.
pub struct AppHandle {
    commands: mpsc::Sender<Command>,
    events: mpsc::Receiver<Event>,
}

impl AppHandle {
    /// Start the application task and return the handle to talk to it.
    ///
    /// Must be called inside a Tokio runtime. Every command runs in its own
    /// task, so a slow request never delays another.
    #[must_use]
    pub fn spawn(app: App) -> Self {
        Self::spawn_with_capacity(app, COMMAND_CAPACITY)
    }

    pub(crate) fn spawn_with_capacity(
        app: App,
        command_capacity: usize,
    ) -> Self {
        let (command_tx, mut command_rx) = mpsc::channel(command_capacity);
        let (event_tx, event_rx) = mpsc::channel(EVENT_CAPACITY);
        tokio::spawn(async move {
            // Ends when the handle (the only command sender) is dropped.
            while let Some(command) = command_rx.recv().await {
                let app = app.clone();
                let event_tx = event_tx.clone();
                tokio::spawn(async move {
                    let event = app.handle(command).await;
                    // An error means the TUI is gone: nobody to tell.
                    let _ = event_tx.send(event).await;
                });
            }
        });
        Self {
            commands: command_tx,
            events: event_rx,
        }
    }

    /// Queue a command without waiting.
    ///
    /// # Errors
    ///
    /// [`SendError::Busy`] when the queue is full, [`SendError::Stopped`]
    /// when the application task is gone.
    pub fn send(&self, command: Command) -> Result<(), SendError> {
        self.commands.try_send(command).map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => SendError::Busy,
            mpsc::error::TrySendError::Closed(_) => SendError::Stopped,
        })
    }

    /// Wait for the next event; `None` when the application has stopped.
    /// Cancel-safe, so it can sit in a `tokio::select!`.
    pub async fn next_event(&mut self) -> Option<Event> {
        self.events.recv().await
    }

    /// The next event if one is already waiting, without blocking.
    pub fn try_next_event(&mut self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}
