//! [`UpdateBug`]: write changes to a Bug, safely.
//!
//! The use case never writes on its own initiative: it needs an
//! [`Approval`], which only exists once the Maintainer has seen the summary
//! of the change and confirmed it. Checks that fail (an email the tracker
//! does not know, a Bug that changed since editing started) stop the write
//! and are reported; only a *forced* approval, a second explicit decision of
//! the Maintainer, goes past them.

use std::sync::Arc;

use b2p_domain::{ActivityEntry, Bug, BugId, BugUpdate, Comment};

use crate::{AppError, TrackerRegistry};

/// The Maintainer's go-ahead for one write.
///
/// Built only from the confirmation dialogs of the TUI, never from
/// configuration or a command-line flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Approval {
    force: bool,
}

impl Approval {
    /// The Maintainer confirmed the summary of the change.
    #[must_use]
    pub const fn confirmed() -> Self {
        Self { force: false }
    }

    /// The Maintainer confirmed the change *and* chose to go past the
    /// failed checks (unknown email, concurrent edit).
    #[must_use]
    pub const fn forced() -> Self {
        Self { force: true }
    }

    /// Whether failed checks may be ignored.
    #[must_use]
    pub const fn is_forced(self) -> bool {
        self.force
    }
}

/// What the tracker says about one email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmailStatus {
    /// A known user.
    Known,
    /// The tracker does not know this email, or hides it.
    Unknown,
    /// The tracker could not tell.
    Unverified(AppError),
}

/// An email and what the tracker says about it.
pub type EmailCheck = (String, EmailStatus);

/// What changed on a Bug since the Maintainer started editing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collision {
    /// The Bug as it is now.
    pub current: Bug,
    /// Comments posted since.
    pub new_comments: Vec<Comment>,
    /// Field changes since.
    pub new_activity: Vec<ActivityEntry>,
}

/// How a submit ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// Written; the Bug as the tracker now holds it.
    Done(Box<Bug>),
    /// Nothing was written: the Bug changed since editing started.
    Collision(Box<Collision>),
    /// Nothing was written: some emails are not known to the tracker.
    BadEmails(Vec<EmailCheck>),
}

/// Check and write an update.
#[derive(Clone)]
pub struct UpdateBug {
    registry: Arc<TrackerRegistry>,
}

impl UpdateBug {
    /// Build the use case over a registry.
    #[must_use]
    pub const fn new(registry: Arc<TrackerRegistry>) -> Self {
        Self { registry }
    }

    /// Ask the tracker about every email the update writes.
    ///
    /// # Errors
    ///
    /// [`AppError::InvalidInput`] when the update is inconsistent,
    /// [`AppError::NoTracker`] when no Bug Tracker handles the Bug.
    pub async fn check_emails(
        &self,
        update: &BugUpdate,
    ) -> Result<Vec<EmailCheck>, AppError> {
        validate(update)?;
        let emails: Vec<String> = update
            .emails_to_check()
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.check_people(&update.bug, &emails).await
    }

    /// Ask the Bug Tracker of `bug` about each of `emails`, as the
    /// Maintainer types them, before any update is complete.
    ///
    /// # Errors
    ///
    /// [`AppError::NoTracker`] when no Bug Tracker handles the Bug.
    pub async fn check_people(
        &self,
        bug: &BugId,
        emails: &[String],
    ) -> Result<Vec<EmailCheck>, AppError> {
        let tracker = self.registry.get(bug.tracker())?;
        let mut checks = Vec::new();
        for email in emails {
            let status = match tracker.find_user(email).await {
                Ok(true) => EmailStatus::Known,
                Ok(false) => EmailStatus::Unknown,
                Err(e) => EmailStatus::Unverified(e),
            };
            checks.push((email.clone(), status));
        }
        Ok(checks)
    }

    /// Write the update. `base` is the Bug as it was when editing started.
    ///
    /// Without a forced approval, nothing is written when an email is not
    /// known or when the Bug changed since `base`.
    ///
    /// # Errors
    ///
    /// [`AppError::InvalidInput`] when the update is inconsistent,
    /// [`AppError::ReadOnly`] without credentials, and whatever the Bug
    /// Tracker returns.
    pub async fn submit(
        &self,
        update: &BugUpdate,
        base: &Bug,
        approval: Approval,
    ) -> Result<UpdateOutcome, AppError> {
        validate(update)?;
        let tracker = self.registry.get(update.bug.tracker())?;
        if !approval.is_forced() {
            let checks = self.check_emails(update).await?;
            if checks.iter().any(|(_, s)| *s != EmailStatus::Known) {
                return Ok(UpdateOutcome::BadEmails(checks));
            }
            let current = tracker.get_bug_fresh(&update.bug).await?;
            if current.updated != base.updated {
                return Ok(UpdateOutcome::Collision(Box::new(collision(
                    base, current,
                ))));
            }
        }
        tracker.update_bug(update).await?;
        let done = match tracker.get_bug_fresh(&update.bug).await {
            Ok(bug) => bug,
            Err(_) => Bug {
                stale: true,
                ..base.clone()
            },
        };
        Ok(UpdateOutcome::Done(Box::new(done)))
    }
}

fn validate(update: &BugUpdate) -> Result<(), AppError> {
    update
        .validate()
        .map_err(|e| AppError::InvalidInput(e.to_string()))
}

fn collision(base: &Bug, current: Bug) -> Collision {
    let last = base.comments.iter().map(|c| c.number).max();
    let new_comments = current
        .comments
        .iter()
        .filter(|c| last.is_none_or(|n| c.number > n))
        .cloned()
        .collect();
    let new_activity = current
        .activity
        .iter()
        .skip(base.activity.len())
        .cloned()
        .collect();
    Collision {
        current,
        new_comments,
        new_activity,
    }
}
