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

fn ctrl_enter() -> KeyEvent {
    KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL)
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
fn ctrl_enter_submits_from_comment_field() {
    let mut model = Model::new();
    open_comment(&mut model, bug(), None);
    assert_eq!(dialog(&model).field, Field::Comment);
    type_text(&mut model, "a useful comment");
    // Plain Enter in comment inserts newline instead of submitting.
    on_key(&mut model, press(KeyCode::Enter));
    assert_eq!(dialog(&model).stage, Stage::Editing);

    // Ctrl-Enter submits the form just like Ctrl-S.
    let commands = on_key(&mut model, ctrl_enter());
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
    assert!(on_key(&mut model, press(KeyCode::Char('f'))).is_empty());
    assert!(matches!(dialog(&model).stage, Stage::ForceConfirm { .. }));
    // Enter does not force anything.
    assert!(on_key(&mut model, press(KeyCode::Enter)).is_empty());
    let commands = on_key(&mut model, press(KeyCode::Char('y')));
    let [Command::SubmitUpdate { approval, .. }] = commands.as_slice() else {
        panic!("expected the forced write: {commands:?}");
    };
    assert!(approval.is_forced());

    // Capital letters also work.
    let (mut model, id) = checking("who@example.com");
    checked(&mut model, id, EmailStatus::Unknown);
    assert!(on_key(&mut model, press(KeyCode::Char('F'))).is_empty());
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

    // Forced: needs the second answer, accepting both lowercase and uppercase.
    let (mut model, id) = submitting();
    let mut event = outcome();
    if let Event::UpdateSubmitted { id: i, .. } = &mut event {
        *i = id;
    }
    on_submitted(&mut model, event);
    assert!(matches!(dialog(&model).stage, Stage::Collision(_)));
    assert!(on_key(&mut model, press(KeyCode::Char('f'))).is_empty());
    let commands = on_key(&mut model, press(KeyCode::Char('y')));
    assert!(matches!(
        commands.as_slice(),
        [Command::SubmitUpdate { approval, .. }] if approval.is_forced()
    ));

    let (mut model, id) = submitting();
    let mut event = outcome();
    if let Event::UpdateSubmitted { id: i, .. } = &mut event {
        *i = id;
    }
    on_submitted(&mut model, event);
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
    open_comment(&mut model, bug(), Some(2));
    assert_eq!(dialog(&model).field, Field::Comment);
    type_text(&mut model, "thanks");
    let update = dialog(&model).build().unwrap();
    let comment = update.comment.unwrap();
    assert!(comment.private);
    assert_eq!(comment.replies_to, Some(2));
    assert!(comment.text.starts_with("(In reply to carol@example.org"));

    // Making it public takes an explicit toggle: p off a text field.
    on_key(&mut model, press(KeyCode::Tab));
    assert_eq!(dialog(&model).field, Field::Private);
    on_key(&mut model, press(KeyCode::Char('p')));
    let comment = dialog(&model).build().unwrap().comment.unwrap();
    assert!(!comment.private);
}

#[test]
fn p_types_a_letter_in_the_comment_and_control_p_makes_it_private() {
    let mut model = Model::new();
    open_comment(&mut model, bug(), None);
    type_text(&mut model, "pp");
    assert_eq!(dialog(&model).comment.text(), "pp");
    assert!(!dialog(&model).is_private());
    on_key(&mut model, ctrl('p'));
    assert!(dialog(&model).is_private());
    assert_eq!(dialog(&model).comment.text(), "pp");
}

#[test]
fn p_switches_privacy_on_the_summary_too() {
    let mut model = Model::new();
    open_comment(&mut model, bug(), None);
    type_text(&mut model, "hello");
    assert!(on_key(&mut model, ctrl('s')).is_empty());
    assert!(matches!(dialog(&model).stage, Stage::Confirm(_)));
    on_key(&mut model, press(KeyCode::Char('p')));
    assert!(dialog(&model).build().unwrap().comment.unwrap().private);
    on_key(&mut model, press(KeyCode::Char('p')));
    assert!(!dialog(&model).build().unwrap().comment.unwrap().private);
}

#[test]
fn a_comment_dialog_has_only_the_comment_and_its_privacy() {
    let mut model = Model::new();
    open_comment(&mut model, bug(), None);
    assert_eq!(dialog(&model).fields(), [Field::Comment, Field::Private]);
    // Nothing to send without text.
    assert!(on_key(&mut model, ctrl('s')).is_empty());
    assert_eq!(dialog(&model).stage, Stage::Editing);
    assert!(dialog(&model).error.is_some());
}

#[test]
fn a_comment_goes_through_the_summary_before_it_is_sent() {
    let mut model = Model::new();
    open_comment(&mut model, bug(), None);
    type_text(&mut model, "hello");
    assert!(on_key(&mut model, ctrl('s')).is_empty());
    let commands = on_key(&mut model, press(KeyCode::Enter));
    let [
        Command::SubmitUpdate {
            update, approval, ..
        },
    ] = commands.as_slice()
    else {
        panic!("expected the write: {commands:?}");
    };
    assert_eq!(*approval, Approval::confirmed());
    assert_eq!(update.comment.as_ref().unwrap().text, "hello");
    assert_eq!(update.summary(&bug()), ["public comment (5 characters)"]);
}

#[test]
fn the_picker_lists_the_comments_and_opens_a_reply() {
    let mut model = Model::new();
    open_picker(&mut model, bug());
    let picker = model.reply_picker.as_ref().unwrap();
    // It starts on the last Comment.
    assert_eq!(picker.cursor, 1);
    on_picker_key(&mut model, press(KeyCode::Char('k')));
    assert_eq!(model.reply_picker.as_ref().unwrap().cursor, 0);
    on_picker_key(&mut model, press(KeyCode::Char('k')));
    assert_eq!(model.reply_picker.as_ref().unwrap().cursor, 0);
    on_picker_key(&mut model, press(KeyCode::Char('j')));

    let commands = on_picker_key(&mut model, press(KeyCode::Enter));
    assert!(matches!(commands.as_slice(), [Command::LoadDraft { .. }]));
    assert!(model.reply_picker.is_none());
    assert_eq!(dialog(&model).reply, Some(2));
    assert_eq!(dialog(&model).fields(), [Field::Comment, Field::Private]);
}

#[test]
fn escape_closes_the_picker_and_a_bug_without_comments_has_none() {
    let mut model = Model::new();
    open_picker(&mut model, bug());
    on_picker_key(&mut model, press(KeyCode::Esc));
    assert!(model.reply_picker.is_none());
    assert!(model.update_dialog.is_none());

    let mut model = Model::new();
    let mut empty = bug();
    empty.comments.clear();
    open_picker(&mut model, empty);
    assert!(model.reply_picker.is_none());
    assert!(model.notice.is_some());
}

#[test]
fn nothing_opens_in_anonymous_mode() {
    let mut model = Model::new();
    model.anonymous = true;
    assert!(open_comment(&mut model, bug(), None).is_empty());
    open_picker(&mut model, bug());
    assert!(model.update_dialog.is_none() && model.reply_picker.is_none());
}

#[test]
fn the_cc_and_needinfo_start_with_what_the_bug_has() {
    let mut bug = bug();
    bug.cc = vec!["a@example.com".into(), "b@example.com".into()];
    bug.needinfo = vec![b2p_app::domain::NeedinfoRequest {
        requestee: "c@example.com".into(),
        requester: "d@example.com".into(),
        date: jiff::Timestamp::UNIX_EPOCH,
    }];
    let mut model = Model::new();
    open(&mut model, bug, Field::Cc);
    assert_eq!(dialog(&model).cc.text(), "a@example.com, b@example.com");
    assert_eq!(dialog(&model).needinfo.text(), "c@example.com");
    // Untouched, they change nothing.
    assert!(dialog(&model).build().is_err());

    // Removing a name from the field removes the person; adding adds.
    on_key(&mut model, ctrl('u'));
    type_text(&mut model, "b@example.com, new@example.com");
    let update = dialog(&model).build().unwrap();
    assert_eq!(update.cc_add, ["new@example.com"]);
    assert_eq!(update.cc_remove, ["a@example.com"]);
    assert!(update.needinfo_set.is_empty() && update.needinfo_clear.is_empty());

    // Only what is added is looked up.
    assert_eq!(update.emails_to_check(), ["new@example.com"]);
}

#[test]
fn clearing_the_needinfo_field_clears_every_request() {
    let mut bug = bug();
    bug.needinfo = vec![b2p_app::domain::NeedinfoRequest {
        requestee: "c@example.com".into(),
        requester: "d@example.com".into(),
        date: jiff::Timestamp::UNIX_EPOCH,
    }];
    let mut model = Model::new();
    open(&mut model, bug, Field::Needinfo);
    on_key(&mut model, ctrl('u'));
    let update = dialog(&model).build().unwrap();
    assert_eq!(update.needinfo_clear, ["c@example.com"]);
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
    open(&mut model, bug(), Field::Cc);
    type_text(&mut model, "a@example.com, b@example.com;c@example.com");
    assert_eq!(
        dialog(&model).build().unwrap().cc_add,
        ["a@example.com", "b@example.com", "c@example.com"]
    );
}

/// A model with the focus on the assignee, `email` typed in it.
fn typed_assignee(email: &str) -> Model {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Assignee);
    type_text(&mut model, email);
    model
}

fn people_check(commands: &[Command]) -> (RequestId, Vec<String>) {
    let check = commands.iter().find_map(|c| match c {
        Command::CheckPeople { id, emails, .. } => Some((*id, emails.clone())),
        _ => None,
    });
    check.unwrap_or_else(|| panic!("no people check: {commands:?}"))
}

#[test]
fn leaving_a_person_field_checks_its_emails_and_shows_checking() {
    let mut model = typed_assignee("dave@example.com");
    let commands = on_key(&mut model, press(KeyCode::Tab));
    let (_, emails) = people_check(&commands);
    assert_eq!(emails, ["dave@example.com"]);
    assert_eq!(
        dialog(&model).person("dave@example.com"),
        Some(&Person::Checking)
    );

    // Coming back and leaving again does not ask twice.
    on_key(&mut model, press(KeyCode::BackTab));
    let again = on_key(&mut model, press(KeyCode::Tab));
    assert!(
        !again
            .iter()
            .any(|c| matches!(c, Command::CheckPeople { .. })),
        "{again:?}"
    );
}

#[test]
fn the_answer_is_shown_next_to_the_field() {
    for (status, shown) in [
        (EmailStatus::Known, "✓ dave@example.com known"),
        (EmailStatus::Unknown, "✗ dave@example.com not known"),
        (
            EmailStatus::Unverified(b2p_app::AppError::NotFound("x".into())),
            "? dave@example.com not checked",
        ),
    ] {
        let mut model = typed_assignee("dave@example.com");
        let commands = on_key(&mut model, press(KeyCode::Tab));
        let (id, _) = people_check(&commands);
        on_people_checked(
            &mut model,
            Event::PeopleChecked {
                id,
                result: Ok(vec![("dave@example.com".into(), status.clone())]),
            },
        );
        let screen = crate::testing::render(90, 34, |frame| {
            crate::view::view(&model, frame);
        });
        let line = screen
            .lines()
            .find(|l| l.contains(shown))
            .unwrap_or_else(|| panic!("`{shown}` not shown:\n{screen}"));
        assert!(!line.contains("Assignee"), "below the field: {line}");
    }
}

#[test]
fn a_failed_check_marks_every_asked_email_unverified() {
    let mut model = Model::new();
    open(&mut model, bug(), Field::Cc);
    type_text(&mut model, " dave@example.com erin@example.org");
    let commands = on_key(&mut model, press(KeyCode::Tab));
    let (id, emails) = people_check(&commands);
    assert_eq!(emails, ["dave@example.com", "erin@example.org"]);
    on_people_checked(
        &mut model,
        Event::PeopleChecked {
            id,
            result: Err(b2p_app::AppError::Unauthorised("hidden".into())),
        },
    );
    for email in &emails {
        assert!(
            matches!(
                dialog(&model).person(email),
                Some(Person::Checked(EmailStatus::Unverified(_)))
            ),
            "{email}"
        );
    }
}

#[test]
fn an_answer_to_an_unknown_check_is_ignored() {
    let mut model = typed_assignee("dave@example.com");
    on_people_checked(
        &mut model,
        Event::PeopleChecked {
            id: RequestId(9999),
            result: Ok(vec![("dave@example.com".into(), EmailStatus::Known)]),
        },
    );
    assert_eq!(dialog(&model).person("dave@example.com"), None);
}

#[test]
fn the_submit_check_is_shown_next_to_the_fields_too() {
    let (mut model, id) = checking("who@example.com");
    checked(&mut model, id, EmailStatus::Unknown);
    assert_eq!(
        dialog(&model).person("WHO@example.com"),
        Some(&Person::Checked(EmailStatus::Unknown))
    );
}
