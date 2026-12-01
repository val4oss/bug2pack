//! The state of the TUI (the Model of the Elm architecture).

use std::collections::HashMap;

use b2p_app::domain::{Bug, BugId, Role, RoleFilter, StatusFilter, Tracker};
use b2p_app::{RequestId, SearchOutcome};

use crate::input::TextInput;
use crate::keymap::Keymap;
use crate::results::ResultsState;
use crate::scroll::Scroller;

/// A screen the Maintainer can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The search box: the first screen.
    Search,
    /// The Bugs found: a list and a preview.
    Results,
    /// One Bug in full, on the whole screen.
    Details,
}

/// How a [`Notice`] should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// Information: a search finished, a hint.
    Info,
    /// Something failed.
    Error,
}

/// A message for the Maintainer, shown in the bottom bar until the next key
/// press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Whether it is information or an error.
    pub kind: NoticeKind,
    /// The text shown.
    pub text: String,
}

impl Notice {
    /// An information message.
    #[must_use]
    pub fn info(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Info,
            text: text.into(),
        }
    }

    /// An error message.
    #[must_use]
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Error,
            text: text.into(),
        }
    }
}

/// Which control or panel has focus on the search screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchFocus {
    /// The search text input box.
    #[default]
    Input,
    /// The role selector line.
    Role,
    /// The status selector line.
    Status,
    /// The saved searches panel.
    Saved,
    /// The recent searches panel.
    Recent,
}

/// State of the search screen.
#[derive(Debug, Clone, Default)]
pub struct SearchState {
    /// The search box.
    pub input: TextInput,
    /// The request whose answer is awaited. An answer to any other request
    /// was superseded and is ignored.
    pub pending: Option<RequestId>,
    /// The outcome of the last finished search, for the list view.
    pub last: Option<SearchOutcome>,
    /// The last executed query, for refreshing.
    pub last_query: Option<b2p_app::domain::SearchQuery>,
    /// Which control or panel currently has keyboard focus.
    pub focus: SearchFocus,
    /// Configured and built-in Saved Searches.
    pub saved: Vec<b2p_app::domain::SavedSearch>,
    /// Selected index in `saved`.
    pub saved_selected: usize,
    /// Most recent searches loaded from storage.
    pub recent: Vec<String>,
    /// Selected index in `recent`.
    pub recent_selected: usize,
    /// Default role filter configured for searches.
    pub default_role: Option<Role>,
    /// Selected role filter.
    pub role_filter: RoleFilter,
    /// Selected status filter.
    pub status_filter: StatusFilter,
}

/// The Bug shown on the details screen.
#[derive(Debug, Clone)]
pub struct DetailsState {
    /// Which Bug is shown.
    pub bug_id: BugId,
    /// What was known when the screen was opened: what the search returned.
    /// It is shown, marked unavailable, if the full Bug cannot be fetched.
    pub fallback: Bug,
    /// The Roles that matched, for an email search.
    pub roles: Vec<Role>,
    /// The scroll position of the screen.
    pub scroll: Scroller,
}

impl DetailsState {
    /// The details of `fallback`, scrolled to the top.
    #[must_use]
    pub fn new(fallback: Bug, roles: Vec<Role>) -> Self {
        Self {
            bug_id: fallback.id.clone(),
            fallback,
            roles,
            scroll: Scroller::new(),
        }
    }
}

/// What the TUI is told when it starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// Running on fake data (`b2p --mock`): the status bar says so.
    pub mock: bool,
    /// Running without an API key: the status bar shows a read-only banner.
    pub anonymous: bool,
    /// Available Saved Searches.
    pub saved_searches: Vec<b2p_app::domain::SavedSearch>,
    /// Configured default role filter.
    pub search_default_role: Option<Role>,
}

/// The help overlay, while it is open.
#[derive(Debug, Clone, Default)]
pub struct HelpState {
    /// The scroll position of the help.
    pub scroll: Scroller,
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
    /// The Bug Tracker a bare number refers to.
    pub default_tracker: Tracker,
    /// The search screen's state.
    pub search: SearchState,
    /// The message in the bottom bar, if any.
    pub notice: Option<Notice>,
    /// The Bugs of the last search that found some.
    pub results: Option<ResultsState>,
    /// The Bug of the details screen, while it is open.
    pub details: Option<DetailsState>,
    /// The help, drawn over the current screen, while it is open.
    pub help: Option<HelpState>,
    /// Whether the data is fake (`--mock`).
    pub mock: bool,
    /// Whether running without credentials (read-only mode).
    pub anonymous: bool,
    /// Frame of the loading spinner; it moves only while loading.
    pub spinner: usize,
    /// Bugs fetched in full, with their Comments, by Bug ID.
    pub bugs: HashMap<BugId, Bug>,
    /// Bugs whose full fetch is under way, by request.
    pub bug_requests: HashMap<RequestId, BugId>,
    /// Bugs that could not be fetched in full, with the reason.
    pub failed: HashMap<BugId, String>,
    /// Trackers known to be unreachable.
    pub offline_trackers: Vec<Tracker>,
    /// Counter behind [`Model::next_request_id`].
    last_request: u64,
}

impl Model {
    /// The state at startup: on the search screen, standard key bindings,
    /// bare numbers meaning Bugs of SUSE Bugzilla.
    #[must_use]
    pub fn new() -> Self {
        Self {
            screens: vec![Screen::Search],
            keymap: Keymap::standard(),
            should_quit: false,
            default_tracker: Tracker::Bugzilla,
            search: SearchState::default(),
            notice: None,
            results: None,
            details: None,
            help: None,
            mock: false,
            anonymous: false,
            spinner: 0,
            bugs: HashMap::new(),
            bug_requests: HashMap::new(),
            failed: HashMap::new(),
            offline_trackers: Vec::new(),
            last_request: 0,
        }
    }

    /// The state at startup for the given settings.
    #[must_use]
    pub fn with_settings(settings: Settings) -> Self {
        let mut model = Self {
            mock: settings.mock,
            anonymous: settings.anonymous,
            ..Self::new()
        };
        model.search.saved = settings.saved_searches;
        model.search.default_role = settings.search_default_role;
        model.search.role_filter = settings.search_default_role.into();
        model
    }

    /// Is an answer awaited? The spinner turns, and the event loop wakes up
    /// regularly to draw it, only while this is true.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.search.pending.is_some() || !self.bug_requests.is_empty()
    }

    /// The visible screen.
    #[must_use]
    pub fn screen(&self) -> Screen {
        // Invariant: `screens` is never empty (see `back`).
        self.screens.last().copied().unwrap_or(Screen::Search)
    }

    /// Open `screen` on top of the current one.
    pub fn push(&mut self, screen: Screen) {
        self.screens.push(screen);
    }

    /// Go back one screen, or ask to quit from the first one.
    pub fn back(&mut self) {
        if self.screens.len() > 1 {
            self.screens.pop();
        } else {
            self.should_quit = true;
        }
    }

    /// A fresh identifier for a request to the application.
    pub fn next_request_id(&mut self) -> RequestId {
        self.last_request = self.last_request.wrapping_add(1);
        RequestId(self.last_request)
    }
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}
