//! Pure domain types and their rules: no I/O, no async.

pub mod annotation;
pub mod bug;
pub mod bug_id;
pub mod cve;
pub mod package;
pub mod role;
pub mod search;
pub mod status;
pub mod thread;
pub mod update;

pub use annotation::{
    Annotation, AnnotationError, BugAnnotations, Note, PackageLink, Tag,
};
pub use bug::{ActivityEntry, Bug, Comment, NeedinfoRequest};
pub use bug_id::{BugId, ParseBugIdError, Tracker};
pub use cve::{Cve, ParseCveError};
pub use package::{
    ChangelogEntry, ChangelogReference, Codestream, Package, ParsePackageError,
    ReferenceTarget, extract_changelog_references, extract_cves,
    extract_references, parse_changes, parse_patch_names, suggest_package,
};
pub use role::{Role, RoleFilter};
pub use search::{RecentSearch, SavedSearch, SearchQuery};
pub use status::{Openness, Status, StatusFilter};
pub use thread::{Thread, ThreadEntry, build_threads};
pub use update::{
    BugUpdate, NewComment, QA_CONTACT, UpdateError, strip_reply_markers,
};
