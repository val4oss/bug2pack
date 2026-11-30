//! The state of the TUI (the Model of the Elm architecture).

use crate::keymap::Keymap;

/// A screen the Maintainer can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The search box: the first screen.
    Search,
}

/// Everything the TUI remembers. Only [`crate::update`] changes it.
#[derive(Debug, Clone)]
pub struct Model {
    /// Screens opened so far, the visible one last. Never empty.
    screens: Vec<Screen>,
    /// The key bindings in use.
    pub keymap: Keymap,
    /// Set when the Maintainer asked to leave.
    pub should_quit: bool,
}

impl Model {
    /// The state at startup: on the search screen, standard key bindings.
    #[must_use]
    pub fn new() -> Self {
        Self {
            screens: vec![Screen::Search],
            keymap: Keymap::standard(),
            should_quit: false,
        }
    }

    /// The visible screen.
    #[must_use]
    pub fn screen(&self) -> Screen {
        // Invariant: `screens` is never empty (see `back`).
        self.screens.last().copied().unwrap_or(Screen::Search)
    }

    /// Go back one screen, or ask to quit from the first one.
    pub fn back(&mut self) {
        if self.screens.len() > 1 {
            self.screens.pop();
        } else {
            self.should_quit = true;
        }
    }
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}
