//! Serde Data Transfer Objects for the SUSE Bugzilla REST API.
//!
//! These match the JSON wire format returned by Bugzilla 5.x.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// The wrapper returned by `GET /rest/bug` and search endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct BugsResponse {
    /// The matching Bugs.
    #[serde(default)]
    pub bugs: Vec<BugDto>,
    /// Any faults reported by Bugzilla for individual requested IDs.
    #[serde(default)]
    pub faults: Vec<FaultDto>,
}

/// A fault reported for an individual Bug ID in a batch request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct FaultDto {
    /// The Bug ID that failed.
    #[serde(default)]
    pub id: Option<u32>,
    /// The error message.
    #[serde(default)]
    pub message: Option<String>,
}

/// A single Bug record from Bugzilla's REST API.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BugDto {
    /// Bug numeric ID.
    pub id: u64,
    /// One-line summary.
    pub summary: String,
    /// Native status name, e.g. "NEW", "RESOLVED".
    pub status: String,
    /// Native resolution, e.g. "FIXED", or empty when open.
    #[serde(default)]
    pub resolution: String,
    /// Whether the bug is considered open by Bugzilla.
    #[serde(default)]
    pub is_open: Option<bool>,
    /// Priority string, e.g. "P3 - Medium".
    #[serde(default)]
    pub priority: Option<String>,
    /// Severity string, e.g. "Normal".
    #[serde(default)]
    pub severity: Option<String>,
    /// Product name, e.g. "SUSE Linux Enterprise Server 15 SP6".
    #[serde(default)]
    pub product: Option<String>,
    /// Component name, e.g. "Network".
    #[serde(default)]
    pub component: Option<String>,
    /// Login email of the assignee.
    #[serde(default)]
    pub assigned_to: Option<String>,
    /// Login email of the QA contact.
    #[serde(default)]
    pub qa_contact: Option<String>,
    /// Login email of the reporter / creator.
    #[serde(default)]
    pub creator: Option<String>,
    /// Creation timestamp (ISO-8601 string).
    #[serde(default)]
    pub creation_time: Option<String>,
    /// Last change timestamp (ISO-8601 string).
    #[serde(default)]
    pub last_change_time: Option<String>,
    /// Deadline date string, e.g. "2024-05-01" or empty/null when unset.
    #[serde(default)]
    pub deadline: Option<String>,
    /// CC list emails.
    #[serde(default)]
    pub cc: Vec<String>,
    /// Bug aliases, often holding CVE numbers.
    #[serde(default)]
    pub alias: Vec<String>,
    /// Flags attached to the Bug (e.g. needinfo).
    #[serde(default)]
    pub flags: Vec<FlagDto>,
}

/// A flag on a Bug or attachment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct FlagDto {
    /// Flag identifier, needed to change one flag among several.
    #[serde(default)]
    pub id: Option<u64>,
    /// Flag name, e.g. "needinfo".
    pub name: String,
    /// Flag status: "?" (requested), "+" (granted), "-" (denied).
    pub status: String,
    /// Who set the flag.
    #[serde(default)]
    pub setter: Option<String>,
    /// Who the flag was requested from (login email).
    #[serde(default)]
    pub requestee: Option<String>,
    /// Timestamp when the flag was created.
    #[serde(default)]
    pub creation_date: Option<String>,
}

/// The response returned by `GET /rest/bug/{id}/comment`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct CommentsResponse {
    /// Map of bug ID string to comments list.
    #[serde(default)]
    pub bugs: HashMap<String, BugCommentsDto>,
}

/// The comments attached to one Bug.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BugCommentsDto {
    /// The comments, in chronological order.
    #[serde(default)]
    pub comments: Vec<CommentDto>,
}

/// A single comment record.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CommentDto {
    /// Unique comment ID on Bugzilla.
    pub id: u64,
    /// Bug ID this comment belongs to.
    pub bug_id: u32,
    /// Comment number: 0 is description, 1.. are replies.
    pub count: u32,
    /// Comment body text.
    pub text: String,
    /// Author login email.
    pub creator: String,
    /// Creation timestamp.
    #[serde(default)]
    pub creation_time: Option<String>,
    /// Whether the comment is restricted to private groups.
    #[serde(default)]
    pub is_private: bool,
}

/// The response returned by `GET /rest/bug/{id}/history`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct HistoryResponse {
    /// History per requested Bug.
    #[serde(default)]
    pub bugs: Vec<BugHistoryDto>,
}

/// History of changes for one Bug.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BugHistoryDto {
    /// Bug ID.
    pub id: u64,
    /// List of change sets.
    #[serde(default)]
    pub history: Vec<HistoryItemDto>,
}

/// A set of changes made at one point in time by one person.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct HistoryItemDto {
    /// When the change happened.
    #[serde(default)]
    pub when: Option<String>,
    /// Who made the change (email).
    pub who: String,
    /// Individual field modifications.
    #[serde(default)]
    pub changes: Vec<ChangeDto>,
}

/// A change to a single field.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ChangeDto {
    /// Field name, e.g. "status", "assigned_to".
    pub field_name: String,
    /// Added / new value.
    #[serde(default)]
    pub added: String,
    /// Removed / old value.
    #[serde(default)]
    pub removed: String,
}

/// An error body returned by Bugzilla REST API.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ErrorResponse {
    /// Always true when an error is returned.
    #[serde(default)]
    pub error: bool,
    /// Error message explaining what went wrong.
    #[serde(default)]
    pub message: Option<String>,
    /// Bugzilla numeric error code.
    #[serde(default)]
    pub code: Option<i64>,
}

/// Request payload for PUT /bug/{id}.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateBugRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qa_contact: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cc: Option<CcUpdateDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<FlagUpdateDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<CommentUpdateDto>,
}

/// CC additions and removals.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CcUpdateDto {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
}

/// Setting or clearing a flag (e.g. needinfo).
///
/// Bugzilla updates the only flag of a name when no `id` is given, so a
/// new request carries `new: true` and a cleared one carries its `id`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagUpdateDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requestee: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new: Option<bool>,
}

/// Comment inside a PUT /bug/{id} request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentUpdateDto {
    pub body: String,
    #[serde(rename = "is_private", skip_serializing_if = "Option::is_none")]
    pub is_private: Option<bool>,
}

/// Request payload for POST /bug/{id}/comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostCommentRequest {
    pub comment: String,
    #[serde(rename = "is_private", skip_serializing_if = "Option::is_none")]
    pub is_private: Option<bool>,
}

/// Response payload from GET /user?names={email}.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct UserResponse {
    #[serde(default)]
    pub users: Vec<UserDto>,
}

/// User returned by Bugzilla user query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct UserDto {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub real_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bug_example_json() {
        let json = include_str!("../tests/fixtures/bug_example.json");
        let resp: BugsResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.bugs.len(), 1);
        let b = &resp.bugs[0];
        assert_eq!(b.id, 1_000_001);
        assert_eq!(b.status, "NEW");
        assert_eq!(b.is_open, Some(true));
        assert_eq!(b.assigned_to.as_deref(), Some("alice@example.com"));
        assert_eq!(b.deadline.as_deref(), Some("2024-04-15"));
    }

    #[test]
    fn parses_error_response() {
        let json =
            r#"{"error":true,"message":"Bug 999 does not exist","code":101}"#;
        let err: ErrorResponse = serde_json::from_str(json).unwrap();
        assert!(err.error);
        assert_eq!(err.code, Some(101));
        assert_eq!(err.message.as_deref(), Some("Bug 999 does not exist"));
    }
}
