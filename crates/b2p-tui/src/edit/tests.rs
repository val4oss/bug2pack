use b2p_app::domain::{BugId, Comment, Openness, Status};
use ratatui::crossterm::event::KeyEventKind;

use super::*;

fn bug() -> Bug {
    let mut bug = Bug::new(
        BugId::Bugzilla(1),
        "curl: crash",
        Status::new("NEW", Openness::Open),
    );
    bug.comments = vec![
        Comment {
            number: 1,
            author: "bob@example.com".into(),
            date: jiff::Timestamp::UNIX_EPOCH,
            text: "public".into(),
            private: false,
            replies_to: None,
        },
        Comment {
            number: 2,
            author: "carol@example.org".into(),
            date: jiff::Timestamp::UNIX_EPOCH,
            text: "secret".into(),
            private: true,
            replies_to: None,
        },
    ];
    bug
}

fn press(code: KeyCode) -> KeyEvent {
    let mut key = KeyEvent::from(code);
    key.kind = KeyEventKind::Press;
    key
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

fn type_text(model: &mut Model, text: &str) {
    for c in text.chars() {
        on_key(model, press(KeyCode::Char(c)));
    }
}

fn dialog(model: &Model) -> &UpdateDialog {
    model.update_dialog.as_ref().expect("dialog is open")
}

/// A model with the dialog open on a Priority change, the form ready to
/// send.
fn ready() -> Model {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Status);
    let d = model.update_dialog.as_mut().unwrap();
    d.priority = 2;
    model
}

/// A model whose dialog asks for `assignee`, waiting for the emails check.
fn checking(assignee: &str) -> (Model, RequestId) {
    let mut model = ready();
    model
        .update_dialog
        .as_mut()
        .unwrap()
        .assignee
        .set_text(assignee);
    let commands = on_key(&mut model, ctrl('s'));
    let [Command::CheckEmails { id, update }] = commands.as_slice() else {
        panic!("expected one email check: {commands:?}");
    };
    assert_eq!(update.assignee.as_deref(), Some(assignee));
    (model, *id)
}

fn checked(model: &mut Model, id: RequestId, status: EmailStatus) {
    let checks = vec![("who@example.com".to_owned(), status)];
    on_emails_checked(
        model,
        Event::EmailsChecked {
            id,
            result: Ok(checks),
        },
    );
}

#[test]
fn nothing_can_be_written_without_credentials() {
    let mut model = Model::new();
    model.anonymous = true;
    let commands = open(&mut model, bug(), Field::Status);
    assert!(commands.is_empty());
    assert!(model.update_dialog.is_none());
    assert!(model.notice.is_some());
}

#[test]
fn opening_asks_for_the_draft() {
    let mut model = Model::new();
    let commands = open(&mut model, bug(), Field::Status);
    assert!(matches!(commands.as_slice(), [Command::LoadDraft { .. }]));
}

#[test]
fn a_saved_draft_fills_the_form() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Status);
    let mut draft = BugUpdate::new(BugId::Bugzilla(1));
    draft.status = Some("RESOLVED".into());
    draft.resolution = Some("FIXED".into());
    draft.comment = Some(NewComment::new("line one\nline two"));
    on_draft_loaded(
        &mut model,
        Event::DraftLoaded {
            id: RequestId(1),
            bug_id: BugId::Bugzilla(1),
            result: Ok(Some(Box::new(draft.clone()))),
        },
    );
    assert_eq!(dialog(&model).build().unwrap(), draft);
}

#[test]
fn resolved_without_a_resolution_is_refused_before_any_request() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Status);
    // RESOLVED is the fourth Status.
    for _ in 0..4 {
        on_key(&mut model, press(KeyCode::Right));
    }
    assert!(dialog(&model).resolution_shown());
    let commands = on_key(&mut model, ctrl('s'));
    assert!(commands.is_empty());
    assert!(
        dialog(&model)
            .error
            .as_deref()
            .unwrap()
            .contains("Resolution")
    );
    assert_eq!(dialog(&model).stage, Stage::Editing);
}

#[test]
fn the_resolution_is_offered_only_with_resolved() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Status);
    assert!(!dialog(&model).fields().contains(&Field::Resolution));
    for _ in 0..4 {
        on_key(&mut model, press(KeyCode::Right));
    }
    assert!(dialog(&model).fields().contains(&Field::Resolution));
    on_key(&mut model, press(KeyCode::Left));
    assert!(!dialog(&model).fields().contains(&Field::Resolution));
}

#[test]
fn without_emails_the_summary_comes_first_and_nothing_is_sent() {
    let mut model = ready();
    let commands = on_key(&mut model, ctrl('s'));
    assert!(commands.is_empty());
    assert_eq!(dialog(&model).stage, Stage::Confirm(Vec::new()));
}

#[test]
fn a_confirmed_update_is_sent_once_the_maintainer_says_yes() {
    let mut model = ready();
    on_key(&mut model, ctrl('s'));
    let commands = on_key(&mut model, press(KeyCode::Char('y')));
    let [
        Command::SubmitUpdate {
            approval, update, ..
        },
    ] = commands.as_slice()
    else {
        panic!("expected the write: {commands:?}");
    };
    assert_eq!(*approval, Approval::confirmed());
    assert_eq!(update.priority.as_deref(), Some("P1 - Urgent"));
    assert!(matches!(dialog(&model).stage, Stage::Submitting(_)));
}

#[test]
fn escape_on_the_summary_goes_back_and_sends_nothing() {
    let mut model = ready();
    on_key(&mut model, ctrl('s'));
    let commands = on_key(&mut model, press(KeyCode::Esc));
    assert!(commands.is_empty());
    assert_eq!(dialog(&model).stage, Stage::Editing);
}

#[test]
fn an_email_is_checked_before_the_summary() {
    let (mut model, id) = checking("who@example.com");
    assert!(matches!(dialog(&model).stage, Stage::Checking(_)));
    // Keys do nothing while waiting, except Esc.
    assert!(on_key(&mut model, press(KeyCode::Enter)).is_empty());
    checked(&mut model, id, EmailStatus::Known);
    let commands = on_key(&mut model, press(KeyCode::Enter));
    assert!(matches!(
        commands.as_slice(),
        [Command::SubmitUpdate { .. }]
    ));
}

#[test]
fn an_unknown_email_cannot_be_confirmed() {
    let (mut model, id) = checking("who@example.com");
    checked(&mut model, id, EmailStatus::Unknown);
    for key in [KeyCode::Enter, KeyCode::Char('y'), KeyCode::Char('Y')] {
        assert!(on_key(&mut model, press(key)).is_empty());
    }
    assert!(matches!(dialog(&model).stage, Stage::Confirm(_)));
}

#[test]
fn an_unverified_email_is_not_a_silent_pass() {
    let (mut model, id) = checking("who@example.com");
    let down = b2p_app::AppError::Unreachable {
        service: "bz".into(),
        reason: "down".into(),
    };
    checked(&mut model, id, EmailStatus::Unverified(down));
    assert!(on_key(&mut model, press(KeyCode::Enter)).is_empty());
    let Stage::Confirm(checks) = &dialog(&model).stage else {
        panic!("not on the summary");
    };
    assert!(problems(checks)[0].contains("could not be checked"));
}

#[test]
fn forcing_takes_a_second_explicit_answer() {
    let (mut model, id) = checking("who@example.com");
    checked(&mut model, id, EmailStatus::Unknown);
    assert!(on_key(&mut model, press(KeyCode::Char('F'))).is_empty());
    assert!(matches!(dialog(&model).stage, Stage::ForceConfirm { .. }));
    // Neither Enter nor a small y forces anything.
    assert!(on_key(&mut model, press(KeyCode::Enter)).is_empty());
    assert!(on_key(&mut model, press(KeyCode::Char('y'))).is_empty());
    let commands = on_key(&mut model, press(KeyCode::Char('Y')));
    let [Command::SubmitUpdate { approval, .. }] = commands.as_slice() else {
        panic!("expected the forced write: {commands:?}");
    };
    assert!(approval.is_forced());
}

#[test]
fn escape_from_the_force_question_goes_back_to_the_summary() {
    let (mut model, id) = checking("who@example.com");
    checked(&mut model, id, EmailStatus::Unknown);
    on_key(&mut model, press(KeyCode::Char('F')));
    assert!(on_key(&mut model, press(KeyCode::Esc)).is_empty());
    assert!(matches!(dialog(&model).stage, Stage::Confirm(_)));
}

fn submitting() -> (Model, RequestId) {
    let mut model = ready();
    on_key(&mut model, ctrl('s'));
    let commands = on_key(&mut model, press(KeyCode::Char('y')));
    let [Command::SubmitUpdate { id, .. }] = commands.as_slice() else {
        panic!("expected the write: {commands:?}");
    };
    (model, *id)
}

#[test]
fn a_collision_can_be_forced_reworked_or_cancelled() {
    let mut current = bug();
    current.summary = "curl: crash (changed)".into();
    let collision = Box::new(Collision {
        current: current.clone(),
        new_comments: Vec::new(),
        new_activity: Vec::new(),
    });
    let outcome = || Event::UpdateSubmitted {
        id: RequestId(0),
        result: Ok(UpdateOutcome::Collision(collision.clone())),
    };

    // Forced: needs the second answer.
    let (mut model, id) = submitting();
    let mut event = outcome();
    if let Event::UpdateSubmitted { id: i, .. } = &mut event {
        *i = id;
    }
    on_submitted(&mut model, event);
    assert!(matches!(dialog(&model).stage, Stage::Collision(_)));
    assert!(on_key(&mut model, press(KeyCode::Char('F'))).is_empty());
    let commands = on_key(&mut model, press(KeyCode::Char('Y')));
    assert!(matches!(
        commands.as_slice(),
        [Command::SubmitUpdate { approval, .. }] if approval.is_forced()
    ));

    // Reworked: the form now rests on the current Bug.
    let (mut model, id) = submitting();
    on_submitted(
        &mut model,
        Event::UpdateSubmitted {
            id,
            result: Ok(UpdateOutcome::Collision(collision.clone())),
        },
    );
    assert!(on_key(&mut model, press(KeyCode::Char('r'))).is_empty());
    assert_eq!(dialog(&model).stage, Stage::Editing);
    assert_eq!(dialog(&model).base.summary, current.summary);

    // Cancelled: the dialog closes and the draft is kept.
    let (mut model, id) = submitting();
    on_submitted(
        &mut model,
        Event::UpdateSubmitted {
            id,
            result: Ok(UpdateOutcome::Collision(collision)),
        },
    );
    let commands = on_key(&mut model, press(KeyCode::Esc));
    assert!(matches!(commands.as_slice(), [Command::SaveDraft { .. }]));
    assert!(model.update_dialog.is_none());
}

#[test]
fn a_finished_write_closes_the_dialog_and_refreshes_the_bug() {
    let (mut model, id) = submitting();
    let mut written = bug();
    written.summary = "curl: crash (written)".into();
    on_submitted(
        &mut model,
        Event::UpdateSubmitted {
            id,
            result: Ok(UpdateOutcome::Done(Box::new(written.clone()))),
        },
    );
    assert!(model.update_dialog.is_none());
    assert_eq!(model.bugs.get(&written.id), Some(&written));
}

#[test]
fn an_answer_to_an_old_request_is_ignored() {
    let (mut model, _) = submitting();
    on_submitted(
        &mut model,
        Event::UpdateSubmitted {
            id: RequestId(999),
            result: Ok(UpdateOutcome::Done(Box::new(bug()))),
        },
    );
    assert!(matches!(dialog(&model).stage, Stage::Submitting(_)));
}

#[test]
fn a_failed_write_comes_back_to_the_form_with_the_reason() {
    let (mut model, id) = submitting();
    on_submitted(
        &mut model,
        Event::UpdateSubmitted {
            id,
            result: Err(b2p_app::AppError::ReadOnly("bz".into())),
        },
    );
    assert_eq!(dialog(&model).stage, Stage::Editing);
    assert!(
        dialog(&model)
            .error
            .as_deref()
            .unwrap()
            .contains("read-only")
    );
}

#[test]
fn a_reply_to_a_private_comment_is_private_until_made_public() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::ReplyTo);
    type_text(&mut model, "2");
    on_key(&mut model, press(KeyCode::Tab));
    assert_eq!(dialog(&model).field, Field::Comment);
    type_text(&mut model, "thanks");
    let update = dialog(&model).build().unwrap();
    let comment = update.comment.unwrap();
    assert!(comment.private);
    assert_eq!(comment.replies_to, Some(2));
    assert!(comment.text.starts_with("(In reply to carol@example.org"));

    // Making it public takes an explicit toggle.
    on_key(&mut model, press(KeyCode::Tab));
    assert_eq!(dialog(&model).field, Field::Private);
    on_key(&mut model, press(KeyCode::Char(' ')));
    let comment = dialog(&model).build().unwrap().comment.unwrap();
    assert!(!comment.private);
}

#[test]
fn a_reply_to_a_missing_comment_is_an_error() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::ReplyTo);
    type_text(&mut model, "9");
    on_key(&mut model, press(KeyCode::Tab));
    type_text(&mut model, "hello");
    assert!(
        dialog(&model)
            .build()
            .unwrap_err()
            .contains("no comment #9")
    );
}

#[test]
fn enter_in_the_comment_starts_a_line_instead_of_sending() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Status);
    for _ in 0..10 {
        on_key(&mut model, press(KeyCode::Tab));
    }
    assert_eq!(dialog(&model).field, Field::Comment);
    type_text(&mut model, "one");
    assert!(on_key(&mut model, press(KeyCode::Enter)).is_empty());
    type_text(&mut model, "two");
    assert_eq!(dialog(&model).comment.text(), "one\ntwo");
    assert_eq!(dialog(&model).stage, Stage::Editing);
}

#[test]
fn escape_keeps_the_draft_and_control_x_discards_it() {
    let mut model = ready();
    let commands = on_key(&mut model, press(KeyCode::Esc));
    assert!(matches!(commands.as_slice(), [Command::SaveDraft { .. }]));
    assert!(model.update_dialog.is_none());

    let mut model = ready();
    let commands = on_key(&mut model, ctrl('x'));
    assert!(matches!(
        commands.as_slice(),
        [Command::DiscardDraft { .. }]
    ));
    assert!(model.update_dialog.is_none());

    // An untouched form leaves no draft behind.
    let mut model = Model::new();
    open(&mut model, bug(), Field::Status);
    assert!(on_key(&mut model, press(KeyCode::Esc)).is_empty());
}

#[test]
fn moving_on_saves_the_draft() {
    let mut model = ready();
    let commands = on_key(&mut model, press(KeyCode::Tab));
    assert!(matches!(commands.as_slice(), [Command::SaveDraft { .. }]));
}

#[test]
fn people_are_split_on_commas_spaces_and_semicolons() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::CcAdd);
    type_text(&mut model, "a@example.com, b@example.com;c@example.com");
    assert_eq!(
        dialog(&model).build().unwrap().cc_add,
        ["a@example.com", "b@example.com", "c@example.com"]
    );
}
