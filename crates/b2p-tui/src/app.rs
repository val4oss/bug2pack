//! The event loop: terminal input and application events in one
//! `tokio::select!`, so the interface never blocks on I/O.

use std::io;
use std::time::Duration;

use b2p_app::AppHandle;
use ratatui::Terminal;
use ratatui::backend::Backend;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event as TermEvent,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use thiserror::Error;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::clipboard::osc52;
use crate::model::{Model, Notice, Settings};
use crate::update::{Msg, update};
use crate::view::view;

/// How often the spinner turns while something is loading.
const TICK: Duration = Duration::from_millis(100);

/// Why the TUI stopped with an error.
#[derive(Debug, Error)]
pub enum TuiError {
    /// The terminal could not be set up, drawn to or restored.
    #[error("terminal error: {0}")]
    Terminal(String),
    /// Reading keyboard input failed.
    #[error("cannot read terminal input: {0}")]
    Input(#[from] io::Error),
}

/// Run the TUI until the Maintainer quits. Blocks the calling thread.
///
/// The terminal is restored on every way out, including a panic.
///
/// # Errors
///
/// [`TuiError`] when the terminal cannot be used.
pub fn run(
    runtime: &Runtime,
    handle: AppHandle,
    settings: Settings,
) -> Result<(), TuiError> {
    install_panic_hook();
    let input = spawn_input_reader()?;
    let mut terminal =
        ratatui::try_init().map_err(|e| TuiError::Terminal(e.to_string()))?;
    // Capture the mouse so that a selection stays inside its box.
    if let Err(e) = execute!(io::stdout(), EnableMouseCapture) {
        tracing::warn!(error = %e, "mouse capture not enabled");
    }
    // Enable keyboard enhancement so modifiers like Ctrl+Enter are reported.
    if let Err(e) = execute!(
        io::stdout(),
        PushKeyboardEnhancementFlags(
            KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
        )
    ) {
        tracing::warn!(error = %e, "keyboard enhancement not enabled");
    }
    let mut model = Model::with_settings(settings);
    let result =
        runtime.block_on(event_loop(&mut terminal, input, handle, &mut model));
    // Nothing to do if it fails: the terminal is being restored anyway.
    let _ = execute!(
        io::stdout(),
        DisableMouseCapture,
        PopKeyboardEnhancementFlags
    );
    ratatui::restore();
    result
}

/// Restore the terminal before the panic message prints, then let the
/// previous hook (the error reporter) print it. Without this, a panic leaves
/// the terminal in raw mode on the alternate screen.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            PopKeyboardEnhancementFlags
        );
        ratatui::restore();
        previous(info);
    }));
}

/// Read terminal events on a dedicated thread and forward them over a
/// channel, so the async loop can wait for them next to application events.
fn spawn_input_reader() -> io::Result<mpsc::Receiver<io::Result<TermEvent>>> {
    let (tx, rx) = mpsc::channel(64);
    std::thread::Builder::new()
        .name("b2p-input".into())
        .spawn(move || {
            loop {
                // Wake up regularly to notice that the loop has ended.
                match event::poll(Duration::from_millis(100)) {
                    Ok(true) => {
                        if tx.blocking_send(event::read()).is_err() {
                            break;
                        }
                    }
                    Ok(false) => {
                        if tx.is_closed() {
                            break;
                        }
                    }
                    Err(e) => {
                        // No listener left: nothing to report to.
                        let _ = tx.blocking_send(Err(e));
                        break;
                    }
                }
            }
        })?;
    Ok(rx)
}

/// Put `text` in the system clipboard.
fn copy_to_clipboard(text: &str) {
    use std::io::Write;
    let mut out = io::stdout();
    if let Err(e) = out.write_all(osc52(text).as_bytes()).and(out.flush()) {
        tracing::warn!(error = %e, "clipboard not written");
    }
}

/// The loop itself, generic over the backend and the input channel so that
/// tests can drive it with a `TestBackend` and scripted events.
pub(crate) async fn event_loop<B: Backend>(
    terminal: &mut Terminal<B>,
    mut input: mpsc::Receiver<io::Result<TermEvent>>,
    mut handle: AppHandle,
    model: &mut Model,
) -> Result<(), TuiError> {
    let init_req = model.next_request_id();
    if let Err(e) =
        handle.send(b2p_app::Command::load_recent_searches(init_req, 10))
    {
        tracing::warn!(error = %e, "initial load_recent_searches not sent");
    }
    let init_ann = model.next_request_id();
    if let Err(e) =
        handle.send(b2p_app::Command::LoadAllAnnotations { id: init_ann })
    {
        tracing::warn!(error = %e, "initial load_all_annotations not sent");
    }
    let init_tracked = model.next_request_id();
    if let Err(e) =
        handle.send(b2p_app::Command::LoadTrackedPackages { id: init_tracked })
    {
        tracing::warn!(error = %e, "initial load_tracked_packages not sent");
    }

    // Wakes the loop to turn the spinner; only listened to while loading, so
    // an idle terminal is not redrawn.
    let mut ticker = tokio::time::interval(TICK);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        terminal
            .draw(|frame| view(model, frame))
            .map_err(|e| TuiError::Terminal(e.to_string()))?;

        if let Some((label, text)) = model.take_copied() {
            copy_to_clipboard(&text);
            model.notice = Some(Notice::info(format!("Copied {label}")));
            continue;
        }

        let msg = tokio::select! {
            biased;

            event = input.recv() => match event {
                Some(Ok(TermEvent::Key(key))) => Msg::Key(key),
                Some(Ok(TermEvent::Mouse(mouse))) => Msg::Mouse(mouse),
                // Resize, focus: nothing to do but redraw.
                Some(Ok(_)) => continue,
                Some(Err(e)) => return Err(e.into()),
                None => break,
            },
            event = handle.next_event() => match event {
                Some(event) => Msg::App(event),
                None => break,
            },
            _ = ticker.tick(),
            if model.is_loading() || model.has_inline_error() => Msg::Tick,
        };

        for command in update(model, msg) {
            if let Err(e) = handle.send(command) {
                tracing::warn!(error = %e, "command not sent");
            }
        }
        if model.should_quit {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::*;
    use crate::testing::test_handle;

    fn key(code: KeyCode) -> io::Result<TermEvent> {
        Ok(TermEvent::Key(KeyEvent::new(code, KeyModifiers::NONE)))
    }

    fn terminal() -> Terminal<TestBackend> {
        let Ok(t) = Terminal::new(TestBackend::new(60, 14));
        t
    }

    /// Run the loop, failing instead of hanging if it never ends.
    async fn run_loop(
        term: &mut Terminal<TestBackend>,
        input: mpsc::Receiver<io::Result<TermEvent>>,
    ) -> Result<(), TuiError> {
        let mut model = Model::new();
        let run = event_loop(term, input, test_handle(), &mut model);
        match tokio::time::timeout(Duration::from_secs(5), run).await {
            Ok(result) => result,
            Err(_) => panic!("the event loop did not stop within 5 seconds"),
        }
    }

    #[tokio::test]
    async fn esc_ends_the_loop_after_drawing_the_first_screen() {
        let (tx, rx) = mpsc::channel(8);
        tx.send(key(KeyCode::Esc)).await.unwrap();
        let mut term = terminal();

        assert!(run_loop(&mut term, rx).await.is_ok());

        assert!(term.backend().to_string().contains("bug2pack"));
    }

    #[tokio::test]
    async fn typed_text_reaches_the_screen_and_q_does_not_quit() {
        let (tx, rx) = mpsc::channel(8);
        for c in "curl q".chars() {
            tx.send(key(KeyCode::Char(c))).await.unwrap();
        }
        tx.send(key(KeyCode::Esc)).await.unwrap();
        let mut term = terminal();

        assert!(run_loop(&mut term, rx).await.is_ok());

        assert!(term.backend().to_string().contains("curl q"));
    }

    #[tokio::test]
    async fn other_events_only_redraw() {
        let (tx, rx) = mpsc::channel(8);
        tx.send(Ok(TermEvent::Resize(30, 4))).await.unwrap();
        tx.send(Ok(TermEvent::FocusGained)).await.unwrap();
        tx.send(key(KeyCode::F(5))).await.unwrap();
        tx.send(key(KeyCode::Esc)).await.unwrap();

        assert!(run_loop(&mut terminal(), rx).await.is_ok());
    }

    #[tokio::test]
    async fn a_closed_input_ends_the_loop() {
        let (tx, rx) = mpsc::channel(8);
        drop(tx);
        assert!(run_loop(&mut terminal(), rx).await.is_ok());
    }

    #[tokio::test]
    async fn an_input_error_is_returned_not_swallowed() {
        let (tx, rx) = mpsc::channel(8);
        tx.send(Err(io::Error::other("tty gone"))).await.unwrap();
        let result = run_loop(&mut terminal(), rx).await;
        assert!(matches!(result, Err(TuiError::Input(_))));
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_search_finishes_while_the_loop_keeps_waking_up() {
        use b2p_fake::FakeBugTracker;

        use crate::testing::test_app_with;

        let tracker = FakeBugTracker::bundled();
        tracker.faults().set_latency(Duration::from_secs(2));
        let handle = AppHandle::spawn(test_app_with(tracker));

        let (tx, rx) = mpsc::channel(16);
        for c in "curl".chars() {
            tx.send(key(KeyCode::Char(c))).await.unwrap();
        }
        tx.send(key(KeyCode::Enter)).await.unwrap();
        // Leave well after the answer is due. The clock is paused, so the
        // wait costs nothing: it jumps to the next timer whenever the loop
        // is idle, so the 2 s of latency pass as 100 ms ticks.
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let ctrl_c =
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
            let _ = tx.send(Ok(TermEvent::Key(ctrl_c))).await;
        });

        let started = tokio::time::Instant::now();
        let mut term = terminal();
        let mut model = Model::new();
        let run = event_loop(&mut term, rx, handle, &mut model);
        let result = tokio::time::timeout(Duration::from_secs(60), run)
            .await
            .expect("the loop did not stop");

        assert!(result.is_ok());
        assert!(started.elapsed() >= Duration::from_secs(5));
        // Loading took 4 s: 2 s for the search, then 2 s for the Comments of
        // the first Bug, which the results screen fetches. The spinner turned
        // about every 100 ms for that long, and stopped when the answers were
        // in; the loop ran until 5 s, so it would be near 50 if it had not.
        assert!(
            (35..=45).contains(&model.spinner),
            "the spinner moved {} times",
            model.spinner
        );
        assert!(!model.is_loading());
        // The last screen drawn, before Ctrl-C, is the results.
        assert!(term.backend().to_string().contains("Bugs (4)"));
    }
}
