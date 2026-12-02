//! The update dialog: change a Bug, comment on it, or reply to a Comment.
//!
//! Nothing is written without the Maintainer's confirmation. The dialog
//! moves through stages: editing, checking the emails with the Bug Tracker,
//! the confirmation summary, and the write. A check that fails (an email the
//! tracker does not know, a Bug that changed since editing started) stops at
//! a warning; going on needs a second, explicit *force* confirmation.

use b2p_app::domain::{Bug, BugUpdate, NewComment};
use b2p_app::{
    Approval, Collision, Command, EmailCheck, EmailStatus, Event, RequestId,
    UpdateOutcome,
};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::input::TextInput;
use crate::model::{Model, Notice};

/// Native Statuses of SUSE Bugzilla the Maintainer can move a Bug to.
pub const STATUSES: [&str; 7] = [
    "NEW",
    "CONFIRMED",
    "IN_PROGRESS",
    "RESOLVED",
    "REOPENED",
    "NEEDINFO",
    "VERIFIED",
];
/// Resolutions of SUSE Bugzilla.
pub const RESOLUTIONS: [&str; 6] = [
    "FIXED",
    "INVALID",
    "WONTFIX",
    "DUPLICATE",
    "WORKSFORME",
    "MOVED",
];
/// Priorities of SUSE Bugzilla.
pub const PRIORITIES: [&str; 6] = [
    "P0 - Crit Sit",
    "P1 - Urgent",
    "P2 - High",
    "P3 - Medium",
    "P4 - Low",
    "P5 - None",
];
/// Severities of SUSE Bugzilla.
pub const SEVERITIES: [&str; 5] =
    ["Critical", "Major", "Normal", "Minor", "Enhancement"];

/// The field of the dialog that has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// New Status.
    Status,
    /// Resolution, with the RESOLVED Status.
    Resolution,
    /// New assignee.
    Assignee,
    /// New QA contact.
    QaContact,
    /// New priority.
    Priority,
    /// New severity.
    Severity,
    /// People to add to CC.
    CcAdd,
    /// People to remove from CC.
    CcRemove,
    /// People to ask for information.
    NeedinfoSet,
    /// People whose Needinfo Request is cleared.
    NeedinfoClear,
    /// The number of the Comment to reply to.
    ReplyTo,
    /// The Comment.
    Comment,
    /// Whether the Comment is private.
    Private,
}

/// Every field, in the order Tab visits them.
const ORDER: [Field; 13] = [
    Field::Status,
    Field::Resolution,
    Field::Assignee,
    Field::QaContact,
    Field::Priority,
    Field::Severity,
    Field::CcAdd,
    Field::CcRemove,
    Field::NeedinfoSet,
    Field::NeedinfoClear,
    Field::ReplyTo,
    Field::Comment,
    Field::Private,
];

/// Why the dialog went past a failed check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    /// Back to the confirmation summary with these email checks.
    Confirm(Vec<EmailCheck>),
    /// Back to the collision report.
    Collision(Box<Collision>),
}

/// Where the dialog is in its progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// The Maintainer fills the form.
    Editing,
    /// The tracker is asked about the emails.
    Checking(RequestId),
    /// The summary of the change, waiting for the Maintainer's answer.
    Confirm(Vec<EmailCheck>),
    /// The Maintainer chose to go past failed checks: asks again.
    ForceConfirm {
        /// What is being ignored.
        reasons: Vec<String>,
        /// Where Esc goes back to.
        back: Back,
    },
    /// The update is being written.
    Submitting(RequestId),
    /// The Bug changed since editing started.
    Collision(Box<Collision>),
}

/// State of the update dialog.
#[derive(Debug, Clone)]
pub struct UpdateDialog {
    /// The Bug being changed.
    pub base: Box<Bug>,
    /// The focused field.
    pub field: Field,
    /// Index in [`STATUSES`] plus one; zero keeps the Status.
    pub status: usize,
    /// Index in [`RESOLUTIONS`] plus one; zero is not chosen yet.
    pub resolution: usize,
    /// Index in [`PRIORITIES`] plus one; zero keeps the priority.
    pub priority: usize,
    /// Index in [`SEVERITIES`] plus one; zero keeps the severity.
    pub severity: usize,
    /// New assignee.
    pub assignee: TextInput,
    /// New QA contact.
    pub qa_contact: TextInput,
    /// People to add to CC.
    pub cc_add: TextInput,
    /// People to remove from CC.
    pub cc_remove: TextInput,
    /// People to ask for information.
    pub needinfo_set: TextInput,
    /// People whose Needinfo Request is cleared.
    pub needinfo_clear: TextInput,
    /// Number of the Comment to reply to.
    pub reply_to: TextInput,
    /// The Comment.
    pub comment: TextInput,
    /// The Maintainer's explicit choice for the Comment's privacy.
    pub private: Option<bool>,
    /// The Comment a restored draft replies to.
    pub draft_reply: Option<u32>,
    /// Progress.
    pub stage: Stage,
    /// The last error, shown in the dialog.
    pub error: Option<String>,
}

impl UpdateDialog {
    /// An empty form for `base`, with the focus on `field`.
    #[must_use]
    pub fn new(base: Bug, field: Field) -> Self {
        Self {
            base: Box::new(base),
            field,
            status: 0,
            resolution: 0,
            priority: 0,
            severity: 0,
            assignee: TextInput::new(),
            qa_contact: TextInput::new(),
            cc_add: TextInput::new(),
            cc_remove: TextInput::new(),
            needinfo_set: TextInput::new(),
            needinfo_clear: TextInput::new(),
            reply_to: TextInput::new(),
            comment: TextInput::multiline(),
            private: None,
            draft_reply: None,
            stage: Stage::Editing,
            error: None,
        }
    }

    /// Fill the form with a saved draft.
    pub fn restore(&mut self, draft: &BugUpdate) {
        let index = |list: &[&str], value: &Option<String>| {
            value
                .as_deref()
                .and_then(|v| {
                    list.iter().position(|o| o.eq_ignore_ascii_case(v))
                })
                .map_or(0, |i| i + 1)
        };
        self.status = index(&STATUSES, &draft.status);
        self.resolution = index(&RESOLUTIONS, &draft.resolution);
        self.priority = index(&PRIORITIES, &draft.priority);
        self.severity = index(&SEVERITIES, &draft.severity);
        let text = |input: &mut TextInput, value: &Option<String>| {
            input.set_text(value.as_deref().unwrap_or_default());
        };
        text(&mut self.assignee, &draft.assignee);
        text(&mut self.qa_contact, &draft.qa_contact);
        self.cc_add.set_text(&draft.cc_add.join(", "));
        self.cc_remove.set_text(&draft.cc_remove.join(", "));
        self.needinfo_set.set_text(&draft.needinfo_set.join(", "));
        self.needinfo_clear
            .set_text(&draft.needinfo_clear.join(", "));
        if let Some(c) = &draft.comment {
            self.comment.set_text(&c.text);
            self.private = Some(c.private);
            self.draft_reply = c.replies_to;
        }
    }

    /// Whether the Resolution field is part of the form.
    #[must_use]
    pub fn resolution_shown(&self) -> bool {
        self.status > 0 && STATUSES[self.status - 1] == "RESOLVED"
    }

    /// Whether the Comment is private as things stand.
    #[must_use]
    pub fn is_private(&self) -> bool {
        self.private
            .unwrap_or_else(|| self.reply_target().is_some_and(|c| c.1))
    }

    /// The (number, private) of the Comment being replied to.
    fn reply_target(&self) -> Option<(u32, bool)> {
        let number = self.reply_to.text().trim().parse::<u32>().ok()?;
        self.base
            .comments
            .iter()
            .find(|c| c.number == number)
            .map(|c| (c.number, c.private))
    }

    /// The options of a select field, and the index chosen.
    #[must_use]
    pub fn select(
        &self,
        field: Field,
    ) -> Option<(&'static [&'static str], usize)> {
        match field {
            Field::Status => Some((&STATUSES, self.status)),
            Field::Resolution => Some((&RESOLUTIONS, self.resolution)),
            Field::Priority => Some((&PRIORITIES, self.priority)),
            Field::Severity => Some((&SEVERITIES, self.severity)),
            _ => None,
        }
    }

    /// The text input behind a field, if it is one.
    #[must_use]
    pub fn input(&self, field: Field) -> Option<&TextInput> {
        Some(match field {
            Field::Assignee => &self.assignee,
            Field::QaContact => &self.qa_contact,
            Field::CcAdd => &self.cc_add,
            Field::CcRemove => &self.cc_remove,
            Field::NeedinfoSet => &self.needinfo_set,
            Field::NeedinfoClear => &self.needinfo_clear,
            Field::ReplyTo => &self.reply_to,
            Field::Comment => &self.comment,
            _ => return None,
        })
    }

    fn input_mut(&mut self, field: Field) -> Option<&mut TextInput> {
        Some(match field {
            Field::Assignee => &mut self.assignee,
            Field::QaContact => &mut self.qa_contact,
            Field::CcAdd => &mut self.cc_add,
            Field::CcRemove => &mut self.cc_remove,
            Field::NeedinfoSet => &mut self.needinfo_set,
            Field::NeedinfoClear => &mut self.needinfo_clear,
            Field::ReplyTo => &mut self.reply_to,
            Field::Comment => &mut self.comment,
            _ => return None,
        })
    }

    /// The fields currently part of the form, in Tab order.
    #[must_use]
    pub fn fields(&self) -> Vec<Field> {
        ORDER
            .into_iter()
            .filter(|f| *f != Field::Resolution || self.resolution_shown())
            .collect()
    }

    fn move_focus(&mut self, step: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.field).unwrap_or(0);
        let next = (at.cast_signed() + step)
            .rem_euclid(fields.len().cast_signed())
            .cast_unsigned();
        self.field = fields[next];
    }

    fn cycle(&mut self, step: isize) {
        let (len, value) = match self.field {
            Field::Status => (STATUSES.len(), &mut self.status),
            Field::Resolution => (RESOLUTIONS.len(), &mut self.resolution),
            Field::Priority => (PRIORITIES.len(), &mut self.priority),
            Field::Severity => (SEVERITIES.len(), &mut self.severity),
            _ => return,
        };
        *value = (value.cast_signed() + step)
            .rem_euclid(len.cast_signed() + 1)
            .cast_unsigned();
        if self.field == Field::Status && !self.resolution_shown() {
            self.resolution = 0;
        }
    }

    /// The update the form describes.
    ///
    /// # Errors
    ///
    /// What is wrong with the form, in words for the Maintainer.
    pub fn build(&self) -> Result<BugUpdate, String> {
        let mut update = BugUpdate::new(self.base.id.clone());
        let pick =
            |list: &[&str], i: usize| (i > 0).then(|| list[i - 1].to_owned());
        update.status = pick(&STATUSES, self.status)
            .filter(|s| !s.eq_ignore_ascii_case(self.base.status.native()));
        if self.resolution_shown() {
            update.resolution = pick(&RESOLUTIONS, self.resolution);
        }
        update.priority = pick(&PRIORITIES, self.priority)
            .filter(|p| self.base.priority.as_deref() != Some(p));
        update.severity = pick(&SEVERITIES, self.severity)
            .filter(|s| self.base.severity.as_deref() != Some(s));
        let one = |input: &TextInput, now: Option<&str>| {
            let text = input.text().trim();
            (!text.is_empty() && now != Some(text)).then(|| text.to_owned())
        };
        update.assignee = one(&self.assignee, self.base.assignee.as_deref());
        update.qa_contact = one(&self.qa_contact, None);
        update.cc_add = people(&self.cc_add);
        update.cc_remove = people(&self.cc_remove);
        update.needinfo_set = people(&self.needinfo_set);
        update.needinfo_clear = people(&self.needinfo_clear);

        let text = self.comment.text().trim();
        if !text.is_empty() {
            update.comment = Some(self.new_comment(text)?);
        }
        update.validate().map_err(|e| e.to_string())?;
        Ok(update)
    }

    fn new_comment(&self, text: &str) -> Result<NewComment, String> {
        let reply = self.reply_to.text().trim();
        if reply.is_empty() {
            return Ok(NewComment {
                text: text.to_owned(),
                private: self.is_private(),
                replies_to: self.draft_reply,
            });
        }
        let number: u32 = reply
            .trim_start_matches('#')
            .parse()
            .map_err(|_| format!("`{reply}` is not a comment number"))?;
        let to = self
            .base
            .comments
            .iter()
            .find(|c| c.number == number)
            .ok_or_else(|| format!("the Bug has no comment #{number}"))?;
        let mut comment = NewComment::reply(to, text);
        comment.private = self.private.unwrap_or(to.private);
        Ok(comment)
    }

    /// The draft to keep: the update as far as it holds anything valid.
    fn draft(&self) -> Option<BugUpdate> {
        let mut update = self.build().ok()?;
        // A draft keeps even what would not pass validation yet.
        update.resolution = update.resolution.or_else(|| {
            (self.resolution > 0)
                .then(|| RESOLUTIONS[self.resolution - 1].into())
        });
        Some(update)
    }
}

fn people(input: &TextInput) -> Vec<String> {
    let mut list: Vec<String> = input
        .text()
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    list.dedup();
    list
}

/// Open the dialog on `base`, with the focus on `field`, and look for a
/// draft to restore.
pub fn open(model: &mut Model, base: Bug, field: Field) -> Vec<Command> {
    if model.anonymous {
        model.notice = Some(Notice::error(
            "read-only: no API key, so nothing can be written",
        ));
        return Vec::new();
    }
    let bug_id = base.id.clone();
    model.update_dialog = Some(UpdateDialog::new(base, field));
    let id = model.next_request_id();
    vec![Command::LoadDraft { id, bug_id }]
}

/// A draft came back: fill the form with it, if it is still being edited.
pub fn on_draft_loaded(model: &mut Model, event: Event) {
    let Event::DraftLoaded { bug_id, result, .. } = event else {
        return;
    };
    let Some(dialog) = model.update_dialog.as_mut() else {
        return;
    };
    if dialog.base.id != bug_id || dialog.stage != Stage::Editing {
        return;
    }
    match result {
        Ok(Some(draft)) => {
            dialog.restore(&draft);
            model.notice = Some(Notice::info("Draft restored"));
        }
        Ok(None) => {}
        Err(e) => dialog.error = Some(format!("draft not restored: {e}")),
    }
}

/// The emails were checked: show the summary.
pub fn on_emails_checked(model: &mut Model, event: Event) {
    let Event::EmailsChecked { id, result } = event else {
        return;
    };
    let Some(dialog) = model.update_dialog.as_mut() else {
        return;
    };
    if dialog.stage != Stage::Checking(id) {
        return;
    }
    match result {
        Ok(checks) => dialog.stage = Stage::Confirm(checks),
        Err(e) => {
            dialog.stage = Stage::Editing;
            dialog.error = Some(e.to_string());
        }
    }
}

/// The write ended.
pub fn on_submitted(model: &mut Model, event: Event) {
    let Event::UpdateSubmitted { id, result } = event else {
        return;
    };
    let Some(dialog) = model.update_dialog.as_mut() else {
        return;
    };
    if dialog.stage != Stage::Submitting(id) {
        return;
    }
    match result {
        Ok(UpdateOutcome::Done(bug)) => {
            let bug_id = bug.id.clone();
            if let Some(details) = &mut model.details
                && details.bug_id == bug_id
            {
                details.fallback = (*bug).clone();
            }
            model.failed.remove(&bug_id);
            model.bugs.insert(bug_id.clone(), *bug);
            model.update_dialog = None;
            model.notice = Some(Notice::info(format!("{bug_id} updated")));
        }
        Ok(UpdateOutcome::Collision(c)) => dialog.stage = Stage::Collision(c),
        Ok(UpdateOutcome::BadEmails(checks)) => {
            dialog.stage = Stage::Confirm(checks);
        }
        Err(e) => {
            dialog.stage = Stage::Editing;
            dialog.error = Some(e.to_string());
        }
    }
}

/// A key press while the dialog is open.
pub fn on_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let Some(mut dialog) = model.update_dialog.take() else {
        return Vec::new();
    };
    let (commands, keep) = match dialog.stage.clone() {
        Stage::Editing => editing(model, &mut dialog, key),
        Stage::Checking(_) if key.code == KeyCode::Esc => {
            dialog.stage = Stage::Editing;
            (Vec::new(), true)
        }
        Stage::Checking(_) | Stage::Submitting(_) => (Vec::new(), true),
        Stage::Confirm(checks) => confirm(model, &mut dialog, &checks, key),
        Stage::ForceConfirm { reasons, back } => {
            force_confirm(model, &mut dialog, &reasons, back, key)
        }
        Stage::Collision(c) => collision(model, &mut dialog, c, key),
    };
    if keep {
        model.update_dialog = Some(dialog);
    }
    commands
}

/// Close the dialog, keeping what was typed as a draft.
fn close(model: &mut Model, dialog: &UpdateDialog) -> Vec<Command> {
    let id = model.next_request_id();
    match dialog.draft() {
        Some(draft) if !draft.is_empty() => {
            model.notice = Some(Notice::info("Draft kept"));
            vec![Command::SaveDraft {
                id,
                draft: Box::new(draft),
            }]
        }
        _ => Vec::new(),
    }
}

fn editing(
    model: &mut Model,
    dialog: &mut UpdateDialog,
    key: KeyEvent,
) -> (Vec<Command>, bool) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    dialog.error = None;
    match key.code {
        KeyCode::Esc => return (close(model, dialog), false),
        KeyCode::Char('x') if ctrl => {
            let id = model.next_request_id();
            model.notice = Some(Notice::info("Draft discarded"));
            let bug_id = dialog.base.id.clone();
            return (vec![Command::DiscardDraft { id, bug_id }], false);
        }
        KeyCode::Char('s') if ctrl => return (submit(model, dialog), true),
        KeyCode::Enter if dialog.field != Field::Comment => {
            return (submit(model, dialog), true);
        }
        KeyCode::Tab => {
            dialog.move_focus(1);
            return (keep_draft(model, dialog), true);
        }
        KeyCode::BackTab => {
            dialog.move_focus(-1);
            return (keep_draft(model, dialog), true);
        }
        _ => {}
    }
    let field = dialog.field;
    if dialog.select(field).is_some() {
        match key.code {
            KeyCode::Left => dialog.cycle(-1),
            KeyCode::Right | KeyCode::Char(' ') => dialog.cycle(1),
            KeyCode::Up => dialog.move_focus(-1),
            KeyCode::Down => dialog.move_focus(1),
            _ => {}
        }
    } else if field == Field::Private {
        match key.code {
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right => {
                dialog.private = Some(!dialog.is_private());
            }
            KeyCode::Up => dialog.move_focus(-1),
            KeyCode::Down => dialog.move_focus(1),
            _ => {}
        }
    } else if field != Field::Comment
        && matches!(key.code, KeyCode::Up | KeyCode::Down)
    {
        dialog.move_focus(if key.code == KeyCode::Up { -1 } else { 1 });
    } else if let Some(input) = dialog.input_mut(field) {
        input.on_key(key);
    }
    (Vec::new(), true)
}

/// Save the draft when the Maintainer moves on, so a crash loses nothing.
fn keep_draft(model: &mut Model, dialog: &UpdateDialog) -> Vec<Command> {
    match dialog.draft() {
        Some(draft) if !draft.is_empty() => {
            let id = model.next_request_id();
            vec![Command::SaveDraft {
                id,
                draft: Box::new(draft),
            }]
        }
        _ => Vec::new(),
    }
}

/// Validate the form, then check the emails with the Bug Tracker.
fn submit(model: &mut Model, dialog: &mut UpdateDialog) -> Vec<Command> {
    let update = match dialog.build() {
        Ok(update) => update,
        Err(e) => {
            dialog.error = Some(e);
            return Vec::new();
        }
    };
    if update.emails_to_check().is_empty() {
        dialog.stage = Stage::Confirm(Vec::new());
        return Vec::new();
    }
    let id = model.next_request_id();
    dialog.stage = Stage::Checking(id);
    vec![Command::CheckEmails {
        id,
        update: Box::new(update),
    }]
}

fn all_known(checks: &[EmailCheck]) -> bool {
    checks.iter().all(|(_, s)| *s == EmailStatus::Known)
}

/// What is wrong with the emails, in words.
#[must_use]
pub fn problems(checks: &[EmailCheck]) -> Vec<String> {
    checks
        .iter()
        .filter_map(|(email, status)| match status {
            EmailStatus::Known => None,
            EmailStatus::Unknown => {
                Some(format!("{email} is not known to the Bug Tracker"))
            }
            EmailStatus::Unverified(e) => {
                Some(format!("{email} could not be checked: {e}"))
            }
        })
        .collect()
}

fn send(
    model: &mut Model,
    dialog: &mut UpdateDialog,
    approval: Approval,
) -> Vec<Command> {
    let update = match dialog.build() {
        Ok(update) => update,
        Err(e) => {
            dialog.stage = Stage::Editing;
            dialog.error = Some(e);
            return Vec::new();
        }
    };
    let id = model.next_request_id();
    dialog.stage = Stage::Submitting(id);
    vec![Command::SubmitUpdate {
        id,
        update: Box::new(update),
        base: dialog.base.clone(),
        approval,
    }]
}

fn confirm(
    model: &mut Model,
    dialog: &mut UpdateDialog,
    checks: &[EmailCheck],
    key: KeyEvent,
) -> (Vec<Command>, bool) {
    match key.code {
        KeyCode::Char('y' | 'Y') | KeyCode::Enter if all_known(checks) => {
            (send(model, dialog, Approval::confirmed()), true)
        }
        KeyCode::Char('F') if !all_known(checks) => {
            dialog.stage = Stage::ForceConfirm {
                reasons: problems(checks),
                back: Back::Confirm(checks.to_vec()),
            };
            (Vec::new(), true)
        }
        KeyCode::Esc | KeyCode::Char('n') => {
            dialog.stage = Stage::Editing;
            (Vec::new(), true)
        }
        _ => (Vec::new(), true),
    }
}

fn force_confirm(
    model: &mut Model,
    dialog: &mut UpdateDialog,
    _reasons: &[String],
    back: Back,
    key: KeyEvent,
) -> (Vec<Command>, bool) {
    match key.code {
        KeyCode::Char('Y') => (send(model, dialog, Approval::forced()), true),
        KeyCode::Esc | KeyCode::Char('n') => {
            dialog.stage = match back {
                Back::Confirm(checks) => Stage::Confirm(checks),
                Back::Collision(c) => Stage::Collision(c),
            };
            (Vec::new(), true)
        }
        _ => (Vec::new(), true),
    }
}

fn collision(
    model: &mut Model,
    dialog: &mut UpdateDialog,
    c: Box<Collision>,
    key: KeyEvent,
) -> (Vec<Command>, bool) {
    match key.code {
        KeyCode::Char('F') => {
            dialog.stage = Stage::ForceConfirm {
                reasons: vec![format!(
                    "{} changed since you started editing",
                    dialog.base.id
                )],
                back: Back::Collision(c),
            };
            (Vec::new(), true)
        }
        KeyCode::Char('r') => {
            *dialog.base = c.current;
            dialog.stage = Stage::Editing;
            dialog.error = Some("reworking on the current Bug".into());
            (Vec::new(), true)
        }
        KeyCode::Esc | KeyCode::Char('c') => (close(model, dialog), false),
        _ => (Vec::new(), true),
    }
}

#[cfg(test)]
mod tests;
