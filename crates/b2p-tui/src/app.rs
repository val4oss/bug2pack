//! The event loop: terminal input and application events in one
//! `tokio::select!`, so the interface never blocks on I/O.

use std::io;
use std::time::Duration;

use b2p_app::AppHandle;
use ratatui::Terminal;
use ratatui::backend::Backend;
use ratatui::crossterm::event::{self, Event as TermEvent};
use thiserror::Error;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

use crate::model::Model;
use crate::update::{Msg, update};
use crate::view::view;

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
pub fn run(runtime: &Runtime, handle: AppHandle) -> Result<(), TuiError> {
    install_panic_hook();
    let input = spawn_input_reader()?;
    let mut terminal =
        ratatui::try_init().map_err(|e| TuiError::Terminal(e.to_string()))?;
    let result = runtime.block_on(event_loop(&mut terminal, input, handle));
    ratatui::restore();
    result
}

/// Restore the terminal before the panic message prints, then let the
/// previous hook (the error reporter) print it. Without this, a panic leaves
/// the terminal in raw mode on the alternate screen.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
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

/// The loop itself, generic over the backend and the input channel so that
/// tests can drive it with a `TestBackend` and scripted events.
pub(crate) async fn event_loop<B: Backend>(
    terminal: &mut Terminal<B>,
    mut input: mpsc::Receiver<io::Result<TermEvent>>,
    mut handle: AppHandle,
) -> Result<(), TuiError> {
    let mut model = Model::new();
    loop {
        terminal
            .draw(|frame| view(&model, frame))
            .map_err(|e| TuiError::Terminal(e.to_string()))?;

        let msg = tokio::select! {
            event = input.recv() => match event {
                Some(Ok(TermEvent::Key(key))) => Msg::Key(key),
                // Resize, focus, mouse: nothing to do but redraw.
                Some(Ok(_)) => continue,
                Some(Err(e)) => return Err(e.into()),
                None => break,
            },
            event = handle.next_event() => match event {
                Some(event) => Msg::App(event),
                None => break,
            },
        };

        for command in update(&mut model, msg) {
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
        let run = event_loop(term, input, test_handle());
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
}
