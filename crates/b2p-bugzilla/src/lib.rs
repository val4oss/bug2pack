//! BugTracker adapter for SUSE Bugzilla (REST).

pub mod client;
pub mod dto;
pub mod mapping;

pub use client::{BugzillaAdapter, DEFAULT_BASE_URL, DEFAULT_NAME, KEY_HEADER};
