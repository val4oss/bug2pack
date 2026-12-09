//! The update dialog: change a Bug, comment on it, or reply to a Comment.
//!
//! Nothing is written without the Maintainer's confirmation. The dialog
//! moves through stages: editing, checking the emails with the Bug Tracker,
//! the confirmation summary, and the write. A check that fails (an email the
//! tracker does not know, a Bug that changed since editing started) stops at
//! a warning; going on needs a second, explicit *force* confirmation.

use std::collections::BTreeMap;

use b2p_app::domain::{
    Bug, BugUpdate, NewComment, QA_CONTACT, strip_reply_markers,
};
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
    /// The people following the Bug.
    Cc,
    /// The people asked for information.
    Needinfo,
    /// The Comment.
    Comment,
    /// Whether the Comment is private.
    Private,
}

/// Every field, in the order Tab visits them.
const ORDER: [Field; 10] = [
    Field::Status,
    Field::Resolution,
    Field::Assignee,
    Field::QaContact,
    Field::Priority,
    Field::Severity,
    Field::Cc,
    Field::Needinfo,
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

/// What the dialog is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The whole form.
    Update,
    /// Only a Comment, or a Reply.
    Comment,
}

/// The list of Comments to choose the one to reply to.
#[derive(Debug, Clone)]
pub struct ReplyPicker {
    /// The Bug whose Comments are listed.
    pub base: Box<Bug>,
    /// The highlighted Comment.
    pub cursor: usize,
}

/// What the Bug Tracker said, so far, about an email typed in a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Person {
    /// The tracker is being asked.
    Checking,
    /// The tracker answered.
    Checked(EmailStatus),
}

/// State of the update dialog.
#[derive(Debug, Clone)]
pub struct UpdateDialog {
    /// The Bug being changed.
    pub base: Box<Bug>,
    /// What the dialog is for.
    pub mode: Mode,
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
    /// The people following the Bug: the ones now, to edit.
    pub cc: TextInput,
    /// The people asked for information: the ones now, to edit.
    pub needinfo: TextInput,
    /// The Comment.
    pub comment: TextInput,
    /// The Maintainer's explicit choice for the Comment's privacy.
    pub private: Option<bool>,
    /// The number of the Comment this one replies to; the reply marker is
    /// added when the update is built.
    pub reply: Option<u32>,
    /// The Comment a restored draft replies to; its text has the marker.
    pub draft_reply: Option<u32>,
    /// Progress.
    pub stage: Stage,
    /// What the Bug Tracker said about each email written, keyed by the
    /// email in lower case; shown next to the field holding it.
    pub people: BTreeMap<String, Person>,
    /// The emails each pending check asks about.
    pub pending: Vec<(RequestId, Vec<String>)>,
    /// The last error, shown in the dialog.
    pub error: Option<String>,
}

impl UpdateDialog {
    /// An empty form for `base`, with the focus on `field`.
    #[must_use]
    pub fn new(base: Bug, field: Field) -> Self {
        let cc = base.cc.join(", ");
        let needinfo = base
            .needinfo
            .iter()
            .map(|n| n.requestee.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut dialog = Self {
            base: Box::new(base),
            mode: Mode::Update,
            field,
            status: 0,
            resolution: 0,
            priority: 0,
            severity: 0,
            assignee: TextInput::new(),
            qa_contact: TextInput::new(),
            cc: TextInput::new(),
            needinfo: TextInput::new(),
            comment: TextInput::multiline(),
            private: None,
            reply: None,
            draft_reply: None,
            stage: Stage::Editing,
            people: BTreeMap::new(),
            pending: Vec::new(),
            error: None,
        };
        dialog.cc.set_text(&cc);
        dialog.needinfo.set_text(&needinfo);
        dialog
    }

    /// A form for a Comment only, replying to Comment `reply` when given.
    #[must_use]
    pub fn comment_only(base: Bug, reply: Option<u32>) -> Self {
        let mut dialog = Self::new(base, Field::Comment);
        dialog.mode = Mode::Comment;
        dialog.reply = reply;
        dialog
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
        if self.mode == Mode::Update {
            self.status = index(&STATUSES, &draft.status);
            self.resolution = index(&RESOLUTIONS, &draft.resolution);
            self.priority = index(&PRIORITIES, &draft.priority);
            self.severity = index(&SEVERITIES, &draft.severity);
            let text = |input: &mut TextInput, value: &Option<String>| {
                input.set_text(value.as_deref().unwrap_or_default());
            };
            text(&mut self.assignee, &draft.assignee);
            text(&mut self.qa_contact, &draft.qa_contact);
            let base = &self.base;
            let kept = |now: Vec<&str>, add: &[String], remove: &[String]| {
                let mut all: Vec<String> = now
                    .into_iter()
                    .filter(|e| !contains(remove, e))
                    .map(str::to_owned)
                    .collect();
                for e in add {
                    if !contains(&all, e) {
                        all.push(e.clone());
                    }
                }
                all.join(", ")
            };
            let cc = kept(
                base.cc.iter().map(String::as_str).collect(),
                &draft.cc_add,
                &draft.cc_remove,
            );
            let needinfo = kept(
                base.needinfo.iter().map(|n| n.requestee.as_str()).collect(),
                &draft.needinfo_set,
                &draft.needinfo_clear,
            );
            self.cc.set_text(&cc);
            self.needinfo.set_text(&needinfo);
        }
        if let Some(c) = &draft.comment {
            let body = strip_reply_markers(&c.text);
            self.comment.set_text(body);
            self.private = Some(c.private);
            self.draft_reply = c.replies_to;
            if self.reply.is_none() {
                self.reply = c.replies_to;
            }
        }
    }

    /// Whether there is a Comment to write.
    #[must_use]
    pub fn comment_present(&self) -> bool {
        !self.comment.text().trim().is_empty()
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
            .unwrap_or_else(|| self.reply_target().is_some_and(|c| c.private))
    }

    /// The Comment being replied to.
    #[must_use]
    pub fn reply_target(&self) -> Option<&b2p_app::domain::Comment> {
        let number = self.reply?;
        self.base.comments.iter().find(|c| c.number == number)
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
            Field::Cc => &self.cc,
            Field::Needinfo => &self.needinfo,
            Field::Comment => &self.comment,
            _ => return None,
        })
    }

    fn input_mut(&mut self, field: Field) -> Option<&mut TextInput> {
        Some(match field {
            Field::Assignee => &mut self.assignee,
            Field::QaContact => &mut self.qa_contact,
            Field::Cc => &mut self.cc,
            Field::Needinfo => &mut self.needinfo,
            Field::Comment => &mut self.comment,
            _ => return None,
        })
    }

    /// The fields currently part of the form, in Tab order.
    #[must_use]
    pub fn fields(&self) -> Vec<Field> {
        if self.mode == Mode::Comment {
            return vec![Field::Comment, Field::Private];
        }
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

    /// The emails `field` writes: a new assignee or QA contact, the people
    /// added to CC or asked for information. Empty for other fields.
    #[must_use]
    pub fn written_emails(&self, field: Field) -> Vec<String> {
        let one = |input: &TextInput, now: Option<&str>| {
            let text = input.text().trim();
            (!text.is_empty() && now != Some(text))
                .then(|| text.to_owned())
                .into_iter()
                .collect()
        };
        match field {
            Field::Assignee => {
                one(&self.assignee, self.base.assignee.as_deref())
            }
            Field::QaContact => one(
                &self.qa_contact,
                self.base.extra.get(QA_CONTACT).map(String::as_str),
            ),
            Field::Cc => changes(&self.base.cc, &people(&self.cc)).0,
            Field::Needinfo => {
                changes(&self.asked(), &people(&self.needinfo)).0
            }
            _ => Vec::new(),
        }
    }

    /// The people asked for information now.
    fn asked(&self) -> Vec<String> {
        self.base
            .needinfo
            .iter()
            .map(|n| n.requestee.clone())
            .collect()
    }

    /// What the tracker said about `email`, if it was asked.
    #[must_use]
    pub fn person(&self, email: &str) -> Option<&Person> {
        self.people.get(&email.to_lowercase())
    }

    /// Record what the tracker said about some emails.
    fn record(&mut self, checks: &[EmailCheck]) {
        for (email, status) in checks {
            self.people
                .insert(email.to_lowercase(), Person::Checked(status.clone()));
        }
    }

    /// The update the form describes.
    ///
    /// # Errors
    ///
    /// What is wrong with the form, in words for the Maintainer.
    pub fn build(&self) -> Result<BugUpdate, String> {
        let mut update = BugUpdate::new(self.base.id.clone());
        if self.mode == Mode::Comment {
            let text = self.comment.text().trim();
            if !text.is_empty() {
                update.comment = Some(self.new_comment(text)?);
            }
            update.validate().map_err(|e| e.to_string())?;
            return Ok(update);
        }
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
        update.assignee = self.written_emails(Field::Assignee).pop();
        update.qa_contact = self.written_emails(Field::QaContact).pop();
        (update.cc_add, update.cc_remove) =
            changes(&self.base.cc, &people(&self.cc));
        (update.needinfo_set, update.needinfo_clear) =
            changes(&self.asked(), &people(&self.needinfo));

        let text = self.comment.text().trim();
        if !text.is_empty() {
            update.comment = Some(self.new_comment(text)?);
        }
        update.validate().map_err(|e| e.to_string())?;
        Ok(update)
    }

    fn new_comment(&self, text: &str) -> Result<NewComment, String> {
        let Some(number) = self.reply else {
            return Ok(NewComment {
                text: text.to_owned(),
                private: self.is_private(),
                replies_to: self.draft_reply,
            });
        };
        let to = self
            .reply_target()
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

/// Whether `list` has `email`, ignoring case.
fn contains<S: AsRef<str>>(list: &[S], email: &str) -> bool {
    list.iter().any(|e| e.as_ref().eq_ignore_ascii_case(email))
}

/// What to add to and remove from `now` to get `wanted`.
fn changes(now: &[String], wanted: &[String]) -> (Vec<String>, Vec<String>) {
    let added = wanted
        .iter()
        .filter(|e| !contains(now, e))
        .cloned()
        .collect();
    let removed = now
        .iter()
        .filter(|e| !contains(wanted, e))
        .cloned()
        .collect();
    (added, removed)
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
    if read_only(model) {
        return Vec::new();
    }
    start(model, UpdateDialog::new(base, field))
}

/// Open the dialog on a Comment only, replying to Comment `reply` if given.
pub fn open_comment(
    model: &mut Model,
    base: Bug,
    reply: Option<u32>,
) -> Vec<Command> {
    if read_only(model) {
        return Vec::new();
    }
    start(model, UpdateDialog::comment_only(base, reply))
}

/// Open the list of Comments to choose the one to reply to.
pub fn open_picker(model: &mut Model, base: Bug) {
    if read_only(model) {
        return;
    }
    if base.comments.is_empty() {
        model.notice =
            Some(Notice::error("this Bug has no Comment to reply to"));
        return;
    }
    let cursor = base.comments.len() - 1;
    model.reply_picker = Some(ReplyPicker {
        base: Box::new(base),
        cursor,
    });
}

fn read_only(model: &mut Model) -> bool {
    if model.anonymous {
        model.notice = Some(Notice::error(
            "read-only: no API key, so nothing can be written",
        ));
    }
    model.anonymous
}

fn start(model: &mut Model, dialog: UpdateDialog) -> Vec<Command> {
    let bug_id = dialog.base.id.clone();
    model.update_dialog = Some(dialog);
    let id = model.next_request_id();
    vec![Command::LoadDraft { id, bug_id }]
}

/// A key press while the list of Comments is open.
pub fn on_picker_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let Some(mut picker) = model.reply_picker.take() else {
        return Vec::new();
    };
    let last = picker.base.comments.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => return Vec::new(),
        KeyCode::Up | KeyCode::Char('k') => {
            picker.cursor = picker.cursor.saturating_sub(1);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            picker.cursor = (picker.cursor + 1).min(last);
        }
        KeyCode::Home | KeyCode::Char('g') => picker.cursor = 0,
        KeyCode::End | KeyCode::Char('G') => picker.cursor = last,
        KeyCode::Enter => {
            let number = picker.base.comments[picker.cursor].number;
            return open_comment(model, *picker.base, Some(number));
        }
        _ => {}
    }
    model.reply_picker = Some(picker);
    Vec::new()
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
        Ok(checks) => {
            dialog.record(&checks);
            dialog.stage = Stage::Confirm(checks);
        }
        Err(e) => {
            dialog.stage = Stage::Editing;
            dialog.error = Some(e.to_string());
        }
    }
}

/// A field's emails were checked: show the answer next to the field.
pub fn on_people_checked(model: &mut Model, event: Event) {
    let Event::PeopleChecked { id, result } = event else {
        return;
    };
    let Some(dialog) = model.update_dialog.as_mut() else {
        return;
    };
    let Some(at) = dialog.pending.iter().position(|(p, _)| *p == id) else {
        return;
    };
    let (_, asked) = dialog.pending.remove(at);
    let checks: Vec<EmailCheck> = match result {
        Ok(checks) => checks,
        Err(e) => asked
            .into_iter()
            .map(|email| (email, EmailStatus::Unverified(e.clone())))
            .collect(),
    };
    dialog.record(&checks);
}

/// Whether a field holds people, whose emails are checked when the focus
/// leaves it.
const fn holds_people(field: Field) -> bool {
    matches!(
        field,
        Field::Assignee | Field::QaContact | Field::Cc | Field::Needinfo
    )
}

/// Ask the tracker about the emails `field` writes that it was not asked
/// about yet.
fn check_field(
    model: &mut Model,
    dialog: &mut UpdateDialog,
    field: Field,
) -> Option<Command> {
    let emails: Vec<String> = dialog
        .written_emails(field)
        .into_iter()
        .filter(|e| e.contains('@') && dialog.person(e).is_none())
        .collect();
    if emails.is_empty() {
        return None;
    }
    for email in &emails {
        dialog.people.insert(email.to_lowercase(), Person::Checking);
    }
    let id = model.next_request_id();
    dialog.pending.push((id, emails.clone()));
    Some(Command::CheckPeople {
        id,
        bug_id: dialog.base.id.clone(),
        emails,
    })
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
            dialog.record(&checks);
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
    let before = dialog.field;
    let (mut commands, keep) = editing_key(model, dialog, key);
    if keep
        && dialog.stage == Stage::Editing
        && dialog.field != before
        && holds_people(before)
    {
        commands.extend(check_field(model, dialog, before));
    }
    (commands, keep)
}

fn editing_key(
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
        KeyCode::Char('s')
        | KeyCode::Enter
        | KeyCode::Char('j')
        | KeyCode::Char('\n')
        | KeyCode::Char('\r')
            if ctrl =>
        {
            return (submit(model, dialog), true);
        }
        KeyCode::Char('p') if ctrl || dialog.input(dialog.field).is_none() => {
            dialog.private = Some(!dialog.is_private());
            return (Vec::new(), true);
        }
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
        KeyCode::Char('f' | 'F') if !all_known(checks) => {
            dialog.stage = Stage::ForceConfirm {
                reasons: problems(checks),
                back: Back::Confirm(checks.to_vec()),
            };
            (Vec::new(), true)
        }
        KeyCode::Char('p') if dialog.comment_present() => {
            dialog.private = Some(!dialog.is_private());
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
        KeyCode::Char('y' | 'Y') => {
            (send(model, dialog, Approval::forced()), true)
        }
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
        KeyCode::Char('f' | 'F') => {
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
