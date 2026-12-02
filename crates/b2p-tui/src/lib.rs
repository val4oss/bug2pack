//! Ratatui views; depends on `b2p-app` only.
//!
//! The structure is Elm-style: a [`Model`] holds the state, [`update`]
//! changes it in response to a [`Msg`], and [`view`] draws it. The event
//! loop in [`run`] ties them to the terminal and to the application.

#[cfg(test)]
mod acceptance;
#[cfg(test)]
mod acceptance_update;
mod app;
mod clipboard;
mod edit;
#[cfg(test)]
mod fuzz;
mod help;
mod input;
mod keymap;
mod model;
mod results;
mod scroll;
#[cfg(test)]
mod testing;
mod update;
mod view;

pub use app::{TuiError, run};
pub use help::{HelpRow, HelpSection, sections as help_sections};
pub use input::TextInput;
pub use keymap::{Action, Keymap};
pub use model::{
    DetailsFocus, DetailsState, HelpState, Model, Notice, NoticeKind, Screen,
    SearchFocus, SearchState, SelectionBounds, Settings, TextSelection, Zone,
};
pub use results::{Column, DisplayRow, Panel, ResultsState, Sort, SplitBy};
pub use scroll::Scroller;
pub use update::{Msg, update};
pub use view::view;
