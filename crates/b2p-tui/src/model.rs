//! The state of the TUI (the Model of the Elm architecture).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use b2p_app::domain::{
    Bug, BugId, Codestream, Package, Role, RoleFilter, StatusFilter, Tracker,
};
use b2p_app::{RequestId, SearchOutcome};
use ratatui::layout::Rect;
use tokio::time::Instant;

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
    /// Groups of Bugs defined by Rules.
    Groups,
    /// Packages view showing build service status per Codestream.
    Packages,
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
    /// Temporary inline error message and expiration instant shown below
    /// the search input box.
    pub inline_error: Option<(String, Instant)>,
}

impl SearchState {
    /// Set a temporary inline error shown below the search box.
    pub fn set_inline_error(
        &mut self,
        message: impl Into<String>,
        duration: Duration,
    ) {
        self.inline_error = Some((message.into(), Instant::now() + duration));
    }

    /// Clear any inline error.
    pub fn clear_inline_error(&mut self) {
        self.inline_error = None;
    }
}

/// Which box has focus on the details screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetailsFocus {
    /// The Details/fields box at the top.
    #[default]
    Fields,
    /// The Comments box.
    Comments,
    /// The Notes box (if any notes exist).
    Notes,
    /// The Activity box (if loaded).
    Activity,
    /// The Package preview panel on the right.
    Packages,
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
    /// Which box is currently focused.
    pub focus: DetailsFocus,
    /// When true, render will ensure the focused box is scrolled into view.
    pub ensure_visible: Cell<bool>,
    /// Whether the package preview pane is enabled by the user.
    pub show_package_preview: bool,
    /// Last observed width of the details area.
    pub terminal_width: Cell<u16>,
    /// Scroll offset for the package preview pane.
    pub preview_scroll: Scroller,
    /// Whether the details are shown as a popup overlay.
    pub as_popup: bool,
}

impl DetailsState {
    /// Minimum width required to show the package preview side pane.
    pub const MIN_PREVIEW_WIDTH: u16 = 110;

    /// The details of `fallback`, scrolled to the top.
    #[must_use]
    pub fn new(fallback: Bug, roles: Vec<Role>) -> Self {
        Self {
            bug_id: fallback.id.clone(),
            fallback,
            roles,
            scroll: Scroller::new(),
            focus: DetailsFocus::Fields,
            ensure_visible: Cell::new(false),
            show_package_preview: true,
            terminal_width: Cell::new(0),
            preview_scroll: Scroller::new(),
            as_popup: false,
        }
    }

    /// The details of `fallback` in a floating popup (no package preview).
    #[must_use]
    pub fn new_popup(fallback: Bug, roles: Vec<Role>) -> Self {
        let mut details = Self::new(fallback, roles);
        details.as_popup = true;
        details.show_package_preview = false;
        details
    }

    /// Whether the package preview pane is currently visible.
    #[must_use]
    pub fn is_preview_visible(&self) -> bool {
        !self.as_popup
            && self.show_package_preview
            && self.terminal_width.get() >= Self::MIN_PREVIEW_WIDTH
    }

    /// Return the list of currently visible/available boxes on Details.
    #[must_use]
    pub fn available_boxes(
        &self,
        has_notes: bool,
        has_activity: bool,
    ) -> Vec<DetailsFocus> {
        let mut boxes = vec![DetailsFocus::Fields, DetailsFocus::Comments];
        if has_notes {
            boxes.push(DetailsFocus::Notes);
        }
        if has_activity {
            boxes.push(DetailsFocus::Activity);
        }
        if self.is_preview_visible() {
            boxes.push(DetailsFocus::Packages);
        }
        boxes
    }

    /// Switch focus to the next or previous box and mark it to be revealed.
    pub fn cycle_focus(
        &mut self,
        has_notes: bool,
        has_activity: bool,
        forward: bool,
    ) {
        let boxes = self.available_boxes(has_notes, has_activity);
        if boxes.is_empty() {
            return;
        }
        let current_idx =
            boxes.iter().position(|b| *b == self.focus).unwrap_or(0);
        let next_idx = if forward {
            (current_idx + 1) % boxes.len()
        } else {
            (current_idx + boxes.len() - 1) % boxes.len()
        };
        self.focus = boxes[next_idx];
        self.ensure_visible.set(true);
    }
}

/// Which panel has focus on the groups screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupsFocus {
    /// The list of Groups on the left.
    #[default]
    Groups,
    /// The list of Bugs in the selected Group.
    Bugs,
}

/// State of the groups screen.
#[derive(Debug, Clone, Default)]
pub struct GroupsState {
    /// Configured Groups and their matching Bugs.
    pub groups: Vec<b2p_app::GroupBugs>,
    /// Selected index in `groups`.
    pub selected_group: usize,
    /// Selected index in the bugs of the selected group.
    pub selected_bug: usize,
    /// Which panel currently has keyboard focus.
    pub focus: GroupsFocus,
    /// Scroll for bugs list.
    pub scroll: Scroller,
    /// Whether groups are being populated.
    pub loading: bool,
    /// Offset for table scrolling.
    pub list_offset: Cell<usize>,
}

impl GroupsState {
    /// Currently selected Group.
    #[must_use]
    pub fn selected_group(&self) -> Option<&b2p_app::GroupBugs> {
        self.groups.get(self.selected_group)
    }

    /// Currently selected Hit in the selected Group.
    #[must_use]
    pub fn selected_hit(&self) -> Option<&b2p_app::SearchHit> {
        self.selected_group()
            .and_then(|g| g.hits.get(self.selected_bug))
    }
}

/// State of the Tag dialog overlay.
#[derive(Debug, Clone)]
pub struct TagDialogState {
    /// The Bug being tagged.
    pub bug_id: BugId,
    /// The text input for typing a tag.
    pub input: TextInput,
}

/// State of the Package Link dialog overlay.
#[derive(Debug, Clone)]
pub struct PackageDialogState {
    /// The Bug being linked.
    pub bug_id: BugId,
    /// The text input for typing a package name.
    pub input: TextInput,
}

/// State of the Note dialog overlay.
#[derive(Debug, Clone)]
pub struct NoteDialogState {
    /// The Bug the note belongs to.
    pub bug_id: BugId,
    /// Creation timestamp if editing an existing note.
    pub existing_created: Option<jiff::Timestamp>,
    /// The text input for typing the note.
    pub input: TextInput,
}

/// Which field in the Group dialog currently has focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupDialogField {
    /// Group name field.
    #[default]
    Name,
    /// Rule expression field.
    Rule,
    /// Optional Saved Search names ("from") field.
    From,
}

/// State of the Group management dialog (add / edit).
#[derive(Debug, Clone)]
pub struct GroupDialogState {
    /// Index in `model.groups.groups` if editing, or `None` if adding.
    pub editing_index: Option<usize>,
    /// Group name input.
    pub name: TextInput,
    /// Rule expression input.
    pub rule: TextInput,
    /// Selected Saved Search names, or empty for (all).
    pub from_selected: Vec<String>,
    /// Available options for From: `(all)` plus saved search names.
    pub from_options: Vec<String>,
    /// Currently highlighted index in the dropdown options list.
    pub from_cursor: usize,
    /// Whether the dropdown menu is currently open.
    pub from_open: bool,
    /// Currently focused field.
    pub field: GroupDialogField,
    /// Error message (e.g. syntax error with column), if any.
    pub error: Option<String>,
}

/// Which box has focus on the packages screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PackagesFocus {
    /// The list of linked Packages on the left.
    #[default]
    List,
    /// The Package Overview box.
    Overview,
    /// A specific Codestream / project box.
    Project(Codestream),
}

/// State of the packages screen (tab 4).
#[derive(Debug, Clone, Default)]
pub struct PackagesState {
    /// Index of the selected package in the list of linked packages.
    pub selected: usize,
    /// Index of the selected bug in the linked bugs list.
    pub selected_bug: usize,
    /// Currently focused package, if any.
    pub active_package: Option<Package>,
    /// Package information loaded per Codestream.
    pub package_info: HashMap<(Package, Codestream), b2p_app::PackageInfo>,
    /// Request IDs currently pending.
    pub pending: std::collections::HashSet<RequestId>,
    /// Errors encountered loading a Codestream.
    pub errors: HashMap<(Package, Codestream), String>,
    /// Packages absent / not built for a Codestream (not an error).
    pub not_found: std::collections::HashSet<(Package, Codestream)>,
    /// Scroll position for package details.
    pub scroll: Scroller,
    /// Which box currently has focus.
    pub focus: PackagesFocus,
    /// Set to true to ensure the focused box is revealed into view on draw.
    pub ensure_visible: Cell<bool>,
    /// Projects whose changelog references are expanded.
    pub expanded_projects: std::collections::HashSet<Codestream>,
    /// Packages and codestreams whose full details (builds, changelog,
    /// requests) have been loaded.
    pub details_loaded: std::collections::HashSet<(Package, Codestream)>,
    /// Pre-extracted changelog references (CVEs, Bugzilla bugs) per
    /// package and codestream.
    pub references: HashMap<
        (Package, Codestream),
        (Vec<b2p_app::domain::Cve>, Vec<b2p_app::domain::BugId>),
    >,
}

impl PackagesState {
    /// Return the list of currently visible/available boxes on Packages.
    #[must_use]
    pub fn available_boxes(
        &self,
        codestreams: &[Codestream],
    ) -> Vec<PackagesFocus> {
        let mut boxes = vec![PackagesFocus::List, PackagesFocus::Overview];
        if self.active_package.is_some() {
            for cs in codestreams {
                boxes.push(PackagesFocus::Project(cs.clone()));
            }
        }
        boxes
    }

    /// Cycle focus between the package list, overview box, and project
    /// boxes, in the display order of `codestreams`.
    pub fn cycle_focus(&mut self, codestreams: &[Codestream], forward: bool) {
        let boxes = self.available_boxes(codestreams);
        if boxes.is_empty() {
            return;
        }
        let current_idx =
            boxes.iter().position(|b| b == &self.focus).unwrap_or(0);
        let next_idx = if forward {
            (current_idx + 1) % boxes.len()
        } else {
            (current_idx + boxes.len() - 1) % boxes.len()
        };
        self.focus = boxes[next_idx].clone();
        self.ensure_visible.set(true);
    }

    /// Move selection up one package in the list.
    pub fn up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
            self.scroll.reset();
            self.focus = PackagesFocus::List;
        }
    }

    /// Move selection down one package in the list.
    pub fn down(&mut self, total: usize) {
        if total > 0 && self.selected + 1 < total {
            self.selected += 1;
            self.scroll.reset();
            self.focus = PackagesFocus::List;
        }
    }

    /// Move bug selection up one in the linked bugs list.
    pub fn bug_up(&mut self) {
        if self.selected_bug > 0 {
            self.selected_bug -= 1;
        }
    }

    /// Move bug selection down one in the linked bugs list.
    pub fn bug_down(&mut self, total: usize) {
        if total > 0 && self.selected_bug + 1 < total {
            self.selected_bug += 1;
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
    /// Configured Groups.
    pub groups: Vec<b2p_app::domain::Group>,
    /// Configured Codestreams to query for Packages.
    pub codestreams: Vec<b2p_app::domain::Codestream>,
    /// Errors encountered while parsing config (e.g. Group rules).
    pub config_errors: Vec<String>,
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
    /// Part of the package details screen.
    Packages,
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
    /// Build Service instances known to be unreachable.
    pub offline_build_services: std::collections::BTreeSet<String>,
    /// Configured Codestreams to query for Packages.
    pub codestreams: Vec<b2p_app::domain::Codestream>,
    /// Annotations attached to Bugs, keyed by Bug ID.
    pub annotations: HashMap<BugId, b2p_app::domain::BugAnnotations>,
    /// State of the groups screen.
    pub groups: GroupsState,
    /// State of the packages screen.
    pub packages: PackagesState,
    /// Active Tag dialog overlay.
    pub tag_dialog: Option<TagDialogState>,
    /// Active Package Link dialog overlay.
    pub package_dialog: Option<PackageDialogState>,
    /// Active Note dialog overlay.
    pub note_dialog: Option<NoteDialogState>,
    /// Active Group management dialog overlay.
    pub group_dialog: Option<GroupDialogState>,
    /// Active dialog to update a Bug.
    pub update_dialog: Option<crate::edit::UpdateDialog>,
    /// The list of Comments, to choose the one to reply to.
    pub reply_picker: Option<crate::edit::ReplyPicker>,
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
            offline_build_services: std::collections::BTreeSet::new(),
            codestreams: Vec::new(),
            annotations: HashMap::new(),
            groups: GroupsState::default(),
            packages: PackagesState::default(),
            tag_dialog: None,
            package_dialog: None,
            note_dialog: None,
            group_dialog: None,
            update_dialog: None,
            reply_picker: None,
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
        if let Some(err) = settings.config_errors.first() {
            model.notice = Some(Notice::error(err.clone()));
        }
        model.codestreams = settings.codestreams;
        model.groups.groups = settings
            .groups
            .into_iter()
            .map(|g| b2p_app::GroupBugs {
                group: g,
                hits: Vec::new(),
            })
            .collect();
        model
    }

    /// Is an answer awaited? The spinner turns, and the event loop wakes up
    /// regularly to draw it, only while this is true.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.search.pending.is_some()
            || !self.bug_requests.is_empty()
            || self.groups.loading
            || !self.packages.pending.is_empty()
    }

    /// Whether the search screen has an active inline error.
    #[must_use]
    pub fn has_inline_error(&self) -> bool {
        self.search
            .inline_error
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() < *until)
    }

    /// Currently selected Bug ID across screens.
    #[must_use]
    pub fn selected_bug_id(&self) -> Option<BugId> {
        match self.screen() {
            Screen::Results => self
                .results
                .as_ref()
                .and_then(|r| r.selected_hit())
                .map(|h| h.bug.id.clone()),
            Screen::Details => self.details.as_ref().map(|d| d.bug_id.clone()),
            Screen::Groups => {
                self.groups.selected_hit().map(|h| h.bug.id.clone())
            }
            Screen::Packages => {
                self.packages.active_package.as_ref().and_then(|pkg| {
                    let bugs = self.linked_bugs_for_package(pkg);
                    bugs.get(self.packages.selected_bug).cloned()
                })
            }
            Screen::Search => None,
        }
    }

    /// Bug IDs linked to a Package in local annotations, sorted.
    #[must_use]
    pub fn linked_bugs_for_package(&self, pkg: &Package) -> Vec<BugId> {
        let mut bugs: Vec<BugId> = self
            .annotations
            .iter()
            .filter(|(_, ann)| {
                ann.package_links.iter().any(|l| &l.package == pkg)
            })
            .map(|(bug_id, _)| bug_id.clone())
            .collect();
        bugs.sort();
        bugs
    }

    /// Unique Packages carrying at least one Package Link, with their count.
    #[must_use]
    pub fn linked_packages(&self) -> Vec<(Package, usize)> {
        let mut counts = std::collections::BTreeMap::new();
        for ann in self.annotations.values() {
            for link in &ann.package_links {
                *counts.entry(link.package.clone()).or_insert(0) += 1;
            }
        }
        counts.into_iter().collect()
    }

    /// Add a Tag to the local annotations cache.
    pub fn add_tag_to_cache(&mut self, tag: b2p_app::domain::Tag) {
        let entry = self.annotations.entry(tag.bug_id().clone()).or_default();
        if !entry.tags.contains(&tag) {
            entry.tags.push(tag);
        }
    }

    /// Remove a Tag from the local annotations cache.
    pub fn remove_tag_from_cache(&mut self, bug_id: &BugId, name: &str) {
        if let Some(entry) = self.annotations.get_mut(bug_id) {
            let name_lower = name.to_lowercase();
            entry.tags.retain(|t| t.name() != name_lower);
        }
    }

    /// Save a Note to the local annotations cache.
    pub fn save_note_to_cache(&mut self, note: b2p_app::domain::Note) {
        let entry = self.annotations.entry(note.bug_id().clone()).or_default();
        if let Some(pos) = entry
            .notes
            .iter()
            .position(|n| n.created() == note.created())
        {
            entry.notes[pos] = note;
        } else {
            entry.notes.push(note);
            entry.notes.sort_by_key(|n| n.created());
        }
    }

    /// Delete a Note from the local annotations cache.
    pub fn delete_note_from_cache(
        &mut self,
        bug_id: &BugId,
        created: jiff::Timestamp,
    ) {
        if let Some(entry) = self.annotations.get_mut(bug_id) {
            entry.notes.retain(|n| n.created() != created);
        }
    }

    /// Add a Package Link to the local annotations cache.
    pub fn add_package_link_to_cache(
        &mut self,
        link: b2p_app::domain::PackageLink,
    ) {
        let entry = self.annotations.entry(link.bug_id.clone()).or_default();
        if !entry
            .package_links
            .iter()
            .any(|l| l.package == link.package)
        {
            entry.package_links.push(link);
        }
    }

    /// Remove a Package Link from the local annotations cache.
    pub fn remove_package_link_from_cache(
        &mut self,
        bug_id: &BugId,
        package: &b2p_app::domain::Package,
    ) {
        if let Some(entry) = self.annotations.get_mut(bug_id) {
            entry.package_links.retain(|l| &l.package != package);
        }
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

    /// Switch directly to `screen`, replacing all screens.
    pub fn switch_to(&mut self, screen: Screen) {
        self.screens = vec![screen];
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
