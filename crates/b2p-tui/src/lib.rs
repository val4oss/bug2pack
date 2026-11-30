//! Ratatui views; depends on `b2p-app` only.
//!
//! The structure is Elm-style: a [`Model`] holds the state, [`update`]
//! changes it in response to a [`Msg`], and [`view`] draws it. The event
//! loop in [`run`] ties them to the terminal and to the application.

mod app;
mod input;
mod keymap;
mod model;
mod results;
#[cfg(test)]
mod testing;
mod update;
mod view;

pub use app::{TuiError, run};
pub use input::TextInput;
pub use keymap::{Action, Keymap};
pub use model::{DetailsState, Model, Notice, NoticeKind, Screen, SearchState};
pub use results::{Column, DisplayRow, Panel, ResultsState, Sort, SplitBy};
pub use update::{Msg, update};
pub use view::view;
