//! The state of the TUI (the Model of the Elm architecture).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use b2p_app::domain::{Bug, BugId, Role, RoleFilter, StatusFilter, Tracker};
use b2p_app::{RequestId, SearchOutcome};
use ratatui::layout::Rect;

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
    /// The Status filter of the search under way: the one chosen when it
    /// was sent, not the one chosen since. Saved Searches use none.
    pub pending_status: StatusFilter,
    /// What the search under way adds to the Recent Searches, if anything.
    pub pending_record: Option<String>,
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

/// A rectangular region on screen that constrains text selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionBounds {
    /// Column of the top-left cell.
    pub x: u16,
    /// Row of the top-left cell.
    pub y: u16,
    /// Width in columns.
    pub width: u16,
    /// Height in rows.
    pub height: u16,
}

impl SelectionBounds {
    /// Create new bounds.
    #[must_use]
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Whether the cell at `(col, row)` is within these bounds.
    #[must_use]
    pub const fn contains(&self, col: u16, row: u16) -> bool {
        col >= self.x
            && col < self.x.saturating_add(self.width)
            && row >= self.y
            && row < self.y.saturating_add(self.height)
    }

    /// Clamp a column to fall within these bounds.
    #[must_use]
    pub const fn clamp_col(&self, col: u16) -> u16 {
        if col < self.x {
            self.x
        } else {
            let max_x = self.x.saturating_add(self.width).saturating_sub(1);
            if col > max_x { max_x } else { col }
        }
    }

    /// Clamp a row to fall within these bounds.
    #[must_use]
    pub const fn clamp_row(&self, row: u16) -> u16 {
        if row < self.y {
            self.y
        } else {
            let max_y = self.y.saturating_add(self.height).saturating_sub(1);
            if row > max_y { max_y } else { row }
        }
    }
}

/// An in-progress or completed text selection bounded to a specific region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSelection {
    /// Bounding rectangle that constrains this selection.
    pub bounds: SelectionBounds,
    /// Anchor cell `(col, row)` where the mouse was pressed.
    pub anchor: (u16, u16),
    /// Current cell `(col, row)` dragged to.
    pub current: (u16, u16),
    /// Whether the user is actively dragging.
    pub dragging: bool,
    /// Name of the selected box or element (for status feedback).
    pub label: String,
}

impl TextSelection {
    /// Create a new selection starting at `(col, row)`.
    #[must_use]
    pub fn new(
        bounds: SelectionBounds,
        col: u16,
        row: u16,
        label: impl Into<String>,
    ) -> Self {
        let clamped = (bounds.clamp_col(col), bounds.clamp_row(row));
        Self {
            bounds,
            anchor: clamped,
            current: clamped,
            dragging: true,
            label: label.into(),
        }
    }

    /// Return `(start, end)` ordered top-left to bottom-right.
    #[must_use]
    pub const fn ordered_points(&self) -> ((u16, u16), (u16, u16)) {
        let (ax, ay) = self.anchor;
        let (cx, cy) = self.current;
        if ay < cy || (ay == cy && ax <= cx) {
            ((ax, ay), (cx, cy))
        } else {
            ((cx, cy), (ax, ay))
        }
    }

    /// Whether this selection covers more than a zero-character click.
    #[must_use]
    pub const fn has_range(&self) -> bool {
        self.anchor.0 != self.current.0 || self.anchor.1 != self.current.1
    }
}

/// What a [`Region`] scrolls with the mouse wheel, if anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// Not scrollable.
    Plain,
    /// Part of the preview panel.
    Preview,
    /// Part of the details screen.
    Details,
}

/// A box or element the last draw made selectable with the mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// Where it is on screen.
    pub bounds: SelectionBounds,
    /// Its name, for the notice after a copy.
    pub label: String,
    /// What the wheel scrolls over it.
    pub zone: Zone,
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
    /// The active mouse text selection, if any.
    pub selection: Option<TextSelection>,
    /// The selectable regions of the last draw; the view fills them in.
    regions: RefCell<Vec<Region>>,
    /// Set when the selection is final: the next draw extracts its text.
    copy_requested: Cell<bool>,
    /// The text the last draw extracted, waiting for the event loop.
    copied: RefCell<Option<(String, String)>>,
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
            selection: None,
            regions: RefCell::new(Vec::new()),
            copy_requested: Cell::new(false),
            copied: RefCell::new(None),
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

    /// Forget the regions; the view calls this before it draws.
    pub(crate) fn clear_regions(&self) {
        self.regions.borrow_mut().clear();
    }

    /// Make `area` selectable under `label`. Empty areas are ignored.
    pub(crate) fn register(&self, area: Rect, label: &str, zone: Zone) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        self.regions.borrow_mut().push(Region {
            bounds: SelectionBounds::new(
                area.x,
                area.y,
                area.width,
                area.height,
            ),
            label: label.to_owned(),
            zone,
        });
    }

    /// The region at a cell; the smallest one when they overlap.
    #[must_use]
    pub fn region_at(&self, col: u16, row: u16) -> Option<Region> {
        self.regions
            .borrow()
            .iter()
            .filter(|r| r.bounds.contains(col, row))
            .min_by_key(|r| {
                u32::from(r.bounds.width) * u32::from(r.bounds.height)
            })
            .cloned()
    }

    /// Ask the next draw to extract the selected text.
    pub(crate) fn request_copy(&self) {
        self.copy_requested.set(true);
    }

    /// Whether the next draw must extract the selected text.
    pub(crate) fn copy_requested(&self) -> bool {
        self.copy_requested.replace(false)
    }

    /// Store the extracted `text` of the region `label`.
    pub(crate) fn set_copied(&self, label: String, text: String) {
        *self.copied.borrow_mut() = Some((label, text));
    }

    /// Take the extracted `(label, text)`, if a draw produced one.
    pub fn take_copied(&self) -> Option<(String, String)> {
        self.copied.borrow_mut().take()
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
