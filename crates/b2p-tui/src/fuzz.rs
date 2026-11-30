//! Random sessions: keys, answers that arrive late or out of order, ticks,
//! hostile characters and resizes, in any order.
//!
//! The plan asks that no key panics in any view. These tests ask for more:
//! after every step the model must still keep the promises the views rely on
//! (see [`check_invariants`]), and every screen must be drawable at any size.
//!
//! The sequences come from a fixed seed, so a failure is reproducible: the
//! message names the seed and the step.

use b2p_app::Command;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};

use crate::model::{Model, Screen};
use crate::testing::{
    check_invariants, drive, press, render, test_app, typing,
};
use crate::update::{Msg, update};
use crate::view::view;

/// A small deterministic generator (an LCG): no dependency needed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    /// A number in `0..n` (`n` must not be 0).
    fn below(&mut self, n: usize) -> usize {
        let n = u64::try_from(n).unwrap_or(1).max(1);
        usize::try_from(self.next() % n).unwrap_or(0)
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }
}

/// The keys of the key map and the ones that are bound to nothing.
fn keys() -> Vec<KeyCode> {
    let mut codes: Vec<KeyCode> = "jkgG/?:rsSbBpP[]quUaAeEcC \t-_0"
        .chars()
        .map(KeyCode::Char)
        .collect();
    codes.extend([
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::F(1),
        KeyCode::F(5),
        KeyCode::Insert,
        KeyCode::Null,
    ]);
    codes
}

/// Characters a person or a Bug Tracker could send: letters of other
/// scripts, wide ones, emoji, combining and joining characters, direction
/// overrides, escapes and control characters.
const TEXT: [char; 16] = [
    'a', 'Z', '7', 'é', 'ж', '日', '🐛', '\u{200d}', '\u{0301}', '\u{feff}',
    '\u{202e}', '\u{2066}', '\u{2028}', '\u{1b}', '\u{7}', '\0',
];

const SIZES: [(u16, u16); 9] = [
    (120, 40),
    (80, 24),
    (40, 12),
    (20, 6),
    (1, 1),
    (0, 0),
    (300, 5),
    (7, 60),
    (250, 90),
];

/// Play `steps` random steps from `start`, checking the model after each.
async fn session(name: &str, seed: u64, start: Model, steps: usize) {
    let app = test_app();
    let mut rng = Rng(seed);
    let mut model = start.clone();
    let mut outstanding: Vec<Command> = Vec::new();
    let codes = keys();
    let mods = [
        KeyModifiers::NONE,
        KeyModifiers::NONE,
        KeyModifiers::NONE,
        KeyModifiers::SHIFT,
        KeyModifiers::CONTROL,
        KeyModifiers::ALT,
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    ];

    for step in 0..steps {
        let context = format!("{name}, seed {seed}, step {step}");
        match rng.below(20) {
            // A key, now and then a release or a repeat of one.
            0..=11 => {
                let mut key = KeyEvent::new(rng.pick(&codes), rng.pick(&mods));
                key.kind = match rng.below(12) {
                    0 => KeyEventKind::Release,
                    1 => KeyEventKind::Repeat,
                    _ => KeyEventKind::Press,
                };
                outstanding.extend(update(&mut model, Msg::Key(key)));
            }
            // Typed text, including characters a terminal cannot be trusted
            // with.
            12..=13 => {
                let c = rng.pick(&TEXT);
                let key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
                outstanding.extend(update(&mut model, Msg::Key(key)));
            }
            14 => {
                outstanding.extend(update(&mut model, Msg::Tick));
            }
            // An answer, any one of those waiting: they arrive out of order,
            // and for requests the Maintainer has since left behind.
            15..=18 if !outstanding.is_empty() => {
                let command =
                    outstanding.swap_remove(rng.below(outstanding.len()));
                let event = app.handle(command).await;
                outstanding.extend(update(&mut model, Msg::App(event)));
            }
            _ => {
                let (w, h) = rng.pick(&SIZES);
                render(w, h, |f| view(&model, f));
            }
        }
        // The same checks, with the step in the message of a failure.
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                check_invariants(&model);
            }));
        if let Err(cause) = result {
            eprintln!("invariant broken: {context}");
            std::panic::resume_unwind(cause);
        }
        if step % 16 == 0 {
            let (w, h) = rng.pick(&SIZES);
            render(w, h, |f| view(&model, f));
        }
        if model.should_quit {
            model = start.clone();
            outstanding.clear();
        }
    }
}

/// The environment variable that sets the length of a session.
const STEPS_VARIABLE: &str = "B2P_FUZZ_STEPS";

/// Steps per session when the variable is not set. Short, so that
/// `just test` stays quick; `just fuzz` sets it much higher.
const DEFAULT_STEPS: usize = 1_500;

/// The length of a session from the text of the variable.
fn parse_steps(value: Option<&str>) -> usize {
    value
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_STEPS)
}

fn steps() -> usize {
    parse_steps(std::env::var(STEPS_VARIABLE).ok().as_deref())
}

#[test]
fn the_length_of_a_session_comes_from_the_environment() {
    assert_eq!(parse_steps(None), DEFAULT_STEPS);
    assert_eq!(parse_steps(Some("40000")), 40_000);
    assert_eq!(parse_steps(Some(" 7 ")), 7);
    // Anything that is not a number is the default, not a silent zero.
    assert_eq!(parse_steps(Some("many")), DEFAULT_STEPS);
    assert_eq!(parse_steps(Some("")), DEFAULT_STEPS);
    // The justfile sets this very name.
    let justfile = include_str!("../../../justfile");
    assert!(justfile.contains(&format!("{STEPS_VARIABLE}={{{{steps}}}}")));
}

#[tokio::test]
async fn random_sessions_from_the_search_screen() {
    for seed in [1, 2, 3] {
        session("search", seed, Model::new(), steps()).await;
    }
}

#[tokio::test]
async fn random_sessions_from_the_results() {
    let mut start = Model::new();
    drive(&mut start, typing("alice@example.com")).await;
    drive(&mut start, [press(KeyCode::Enter)]).await;
    assert_eq!(start.screen(), Screen::Results);
    for seed in [11, 12, 13] {
        session("results", seed, start.clone(), steps()).await;
    }
}

#[tokio::test]
async fn random_sessions_from_the_details() {
    let mut start = Model::new();
    drive(&mut start, typing("CVE-2024-1001")).await;
    drive(&mut start, [press(KeyCode::Enter), press(KeyCode::Enter)]).await;
    assert_eq!(start.screen(), Screen::Details);
    for seed in [21, 22] {
        session("details", seed, start.clone(), steps()).await;
    }
}

#[tokio::test]
async fn random_sessions_from_the_help() {
    let mut start = Model::new();
    drive(&mut start, typing("curl")).await;
    drive(&mut start, [press(KeyCode::Enter), press(KeyCode::F(1))]).await;
    assert!(start.help.is_some());
    for seed in [31, 32] {
        session("help", seed, start.clone(), steps()).await;
    }
}
