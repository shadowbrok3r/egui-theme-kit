//! The session list and the new-session button.

use std::cell::Cell;
use std::hash::Hash;

use egui::{AsIdSalt, Context, CursorIcon, DragAndDrop, Id, IdSalt, PointerButton, Response, Ui};

use super::row::{Fold, SessionItem, paint_drag_ghost};
use super::tree::{self, TreeGuide};
use crate::chat::icons::ChatIcons;
use crate::chat::types::{ClockFormat, CowStr, SessionStatus, TimeFormat, Tone, UnixMs};
use crate::controls::{
    ButtonKind, Icon, MenuItem, PaletteItem, Section, TextButton, fuzzy_match, hairline, kit,
    menu_item, menu_separator, popup_menu, search_field, section_label,
};

/// How a session row is styled and sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RowKind {
    #[default]
    Normal,
    Pinned,
    Manager,
    Inbox,
}

impl RowKind {
    /// Badge text and tone of the kind; none for plain and pinned rows.
    pub fn badge(self) -> Option<(&'static str, Tone)> {
        match self {
            Self::Normal | Self::Pinned => None,
            Self::Manager => Some(("Manager", Tone::Accent)),
            Self::Inbox => Some(("Inbox", Tone::Info)),
        }
    }
}

/// One session in the list: title, subtitle, status, last update and unread count.
#[derive(Clone, Debug)]
pub struct SessionRow<'a, K> {
    pub key: K,
    pub title: CowStr<'a>,
    pub subtitle: CowStr<'a>,
    pub status: SessionStatus,
    pub updated: Option<UnixMs>,
    pub unread: u32,
    pub kind: RowKind,
    /// Nesting level under the row above; rows are listed parent before children.
    pub depth: u8,
}

impl<'a, K> SessionRow<'a, K> {
    pub fn new(key: K, title: impl Into<CowStr<'a>>) -> Self {
        Self {
            key,
            title: title.into(),
            subtitle: CowStr::Borrowed(""),
            status: SessionStatus::Idle,
            updated: None,
            unread: 0,
            kind: RowKind::Normal,
            depth: 0,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<CowStr<'a>>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    pub fn status(mut self, status: SessionStatus) -> Self {
        self.status = status;
        self
    }

    pub fn updated(mut self, at: UnixMs) -> Self {
        self.updated = Some(at);
        self
    }

    pub fn unread(mut self, count: u32) -> Self {
        self.unread = count;
        self
    }

    pub fn kind(mut self, kind: RowKind) -> Self {
        self.kind = kind;
        self
    }

    /// Nests the row `depth` levels under the nearest shallower row above it.
    pub fn depth(mut self, depth: u8) -> Self {
        self.depth = depth;
        self
    }
}

/// Whether a row titled `title` over `subtitle` matches the search `query`.
pub(super) fn row_matches(query: &str, title: &str, subtitle: &str) -> bool {
    let query = query.trim();
    query.is_empty()
        || fuzzy_match(query, title).is_some()
        || fuzzy_match(query, subtitle).is_some()
}

/// A titled, foldable group of rows.
#[derive(Clone, Debug)]
pub struct SessionSection<'a, K> {
    pub title: CowStr<'a>,
    pub rows: &'a [SessionRow<'a, K>],
    pub collapsed_by_default: bool,
}

/// An app-supplied entry of a row's context menu.
#[derive(Clone, Debug)]
pub struct MenuEntry<'a, M> {
    pub id: M,
    pub label: CowStr<'a>,
    pub icon: Option<Icon>,
    pub danger: bool,
}

/// How a row menu entry appears on one row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MenuEntryState {
    #[default]
    Shown,
    Disabled,
    Hidden,
}

/// Decides per row how each [`MenuEntry`] appears.
pub type RowMenuState<'a, K, M> = &'a dyn Fn(&K, &M) -> MenuEntryState;

/// Decides per row whether a [`SessionList::draggable`] list lets it be dragged.
pub type RowDraggable<'a, K> = &'a dyn Fn(&K) -> bool;

/// What the user did in the session list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionListAction<K, M> {
    Open(K),
    Menu { key: K, item: M },
    MentionInChat(K),
}

/// The list's action and the row whose drag began this frame.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionListResponse<K, M> {
    pub action: Option<SessionListAction<K, M>>,
    /// The key of the row whose drag began this frame; [`egui::DragAndDrop`] carries its [`SessionDrag`] until the pointer is released.
    pub dragged: Option<K>,
}

/// The [`egui::DragAndDrop`] payload of a row dragged out of a [`SessionList::draggable`] list: the row's key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionDrag<K>(pub K);

/// Sets the drag payload of the row keyed `key`.
type DragPayload<K> = fn(&Context, &K);

/// Pinned rows, then sections, with an optional search field.
pub struct SessionList<'a, K, M> {
    id_salt: IdSalt,
    pinned: &'a [SessionRow<'a, K>],
    sections: &'a [SessionSection<'a, K>],
    selected: Option<&'a K>,
    open: &'a [K],
    search: Option<&'a mut String>,
    icon_only: bool,
    row_menu: &'a [MenuEntry<'a, M>],
    row_menu_state: Option<RowMenuState<'a, K, M>>,
    mention_entry: bool,
    time_format: Option<&'a dyn TimeFormat>,
    now: Option<UnixMs>,
    child_noun: (&'a str, &'a str),
    drag: Option<DragPayload<K>>,
    row_draggable: Option<RowDraggable<'a, K>>,
}

/// What every row of one list draws with.
struct RowCtx<'a, K, M> {
    id: Id,
    selected: Option<&'a K>,
    open: &'a [K],
    icon_only: bool,
    row_menu: &'a [MenuEntry<'a, M>],
    row_menu_state: Option<RowMenuState<'a, K, M>>,
    mention_entry: bool,
    format: &'a dyn TimeFormat,
    now: Option<UnixMs>,
    child_noun: (&'a str, &'a str),
    drag: Option<DragPayload<K>>,
    row_draggable: Option<RowDraggable<'a, K>>,
    /// The row whose drag began this frame.
    dragged: Cell<Option<K>>,
}

/// Sets `key`'s [`SessionDrag`] as the drag-and-drop payload.
fn set_payload<K: Clone + Send + Sync + 'static>(ctx: &Context, key: &K) {
    DragAndDrop::set_payload(ctx, SessionDrag(key.clone()));
}

/// One row as drawn: its tree connector and fold chip, if any.
struct Shown<'r, 'a, K> {
    row: &'r SessionRow<'a, K>,
    index: usize,
    guide: Option<TreeGuide>,
    fold: Option<(u32, bool)>,
}

impl<'a, K: Clone + Hash + PartialEq, M: Clone> SessionList<'a, K, M> {
    pub fn new(id_salt: impl AsIdSalt, sections: &'a [SessionSection<'a, K>]) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            pinned: &[],
            sections,
            selected: None,
            open: &[],
            search: None,
            icon_only: false,
            row_menu: &[],
            row_menu_state: None,
            mention_entry: false,
            time_format: None,
            now: None,
            child_noun: ("child", "children"),
            drag: None,
            row_draggable: None,
        }
    }

    pub fn pinned(mut self, rows: &'a [SessionRow<'a, K>]) -> Self {
        self.pinned = rows;
        self
    }

    pub fn selected(mut self, key: Option<&'a K>) -> Self {
        self.selected = key;
        self
    }

    /// Rows open elsewhere, such as in split panes, besides the selected one; each gets a faint accent bar and keeps its parent unfolded.
    pub fn open_keys(mut self, keys: &'a [K]) -> Self {
        self.open = keys;
        self
    }

    /// Makes rows drag-and-drop sources carrying [`SessionDrag`], reported in [`SessionListResponse::dragged`]; a dragging row no longer scrolls the list by touch.
    pub fn draggable(mut self, on: bool) -> Self
    where
        K: Send + Sync + 'static,
    {
        self.drag = on.then_some(set_payload::<K> as DragPayload<K>);
        self
    }

    /// Keeps rows for which `can` returns false, such as action rows, out of [`SessionList::draggable`]; every row drags without it.
    pub fn row_draggable(mut self, can: RowDraggable<'a, K>) -> Self {
        self.row_draggable = Some(can);
        self
    }

    /// Adds a search field bound to `query`.
    pub fn search(mut self, query: &'a mut String) -> Self {
        self.search = Some(query);
        self
    }

    /// Draws status icons only, for a collapsed sidebar.
    pub fn icon_only(mut self, icon_only: bool) -> Self {
        self.icon_only = icon_only;
        self
    }

    pub fn row_menu(mut self, entries: &'a [MenuEntry<'a, M>]) -> Self {
        self.row_menu = entries;
        self
    }

    /// Hides or disables row menu entries per row; every entry shows without it.
    pub fn row_menu_state(mut self, state: RowMenuState<'a, K, M>) -> Self {
        self.row_menu_state = Some(state);
        self
    }

    /// Adds Mention in chat to every row menu; off by default.
    pub fn mention_entry(mut self, show: bool) -> Self {
        self.mention_entry = show;
        self
    }

    /// Formats the updated times; [`crate::chat::ClockFormat`] by default.
    pub fn time_format(mut self, format: &'a dyn TimeFormat, now: Option<UnixMs>) -> Self {
        self.time_format = Some(format);
        self.now = now;
        self
    }

    /// Singular and plural names of a nested row, read out by fold chips.
    pub fn child_noun(mut self, singular: &'a str, plural: &'a str) -> Self {
        self.child_noun = (singular, plural);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<SessionListAction<K, M>> {
        self.show_response(ui).action
    }

    /// Draws the list; returns its action and the row whose drag began.
    pub fn show_response(self, ui: &mut Ui) -> SessionListResponse<K, M> {
        let Self {
            id_salt,
            pinned,
            sections,
            selected,
            open,
            search,
            icon_only,
            row_menu,
            row_menu_state,
            mention_entry,
            time_format,
            now,
            child_noun,
            drag,
            row_draggable,
        } = self;
        let id = ui.make_persistent_id(id_salt);
        let fallback = ClockFormat::default();
        let c = RowCtx {
            id,
            selected,
            open,
            icon_only,
            row_menu,
            row_menu_state,
            mention_entry,
            format: time_format.unwrap_or(&fallback),
            now: now.or_else(UnixMs::now),
            child_noun,
            drag,
            row_draggable,
            dragged: Cell::new(None),
        };
        let query = match search {
            Some(query) if !icon_only => {
                let width = ui.available_width();
                search_field(ui, query, "Search sessions", width);
                query.trim().to_owned()
            }
            Some(query) => query.trim().to_owned(),
            None => String::new(),
        };
        let mut action = None;
        for row in pinned
            .iter()
            .filter(|r| row_matches(&query, &r.title, &r.subtitle))
        {
            let shown = Shown {
                row,
                index: 0,
                guide: None,
                fold: None,
            };
            action = action.or(row_ui(ui, &c, &shown));
        }
        for (i, section) in sections.iter().enumerate() {
            let rows = visible_rows(ui, &c, section.rows, &query);
            if rows.is_empty() && !query.is_empty() {
                continue;
            }
            if icon_only {
                hairline(ui);
                for row in rows.iter().filter(|r| r.guide.is_none_or(|g| g.depth == 0)) {
                    action = action.or(row_ui(ui, &c, row));
                }
                continue;
            }
            let roots = rows.iter().filter(|r| r.guide.is_none_or(|g| g.depth == 0));
            let count = roots.count().to_string();
            let forced = (!query.is_empty()).then_some(true);
            let picked = Section::new(("section", i), &section.title)
                .id(id.with(("section", i)))
                .default_open(!section.collapsed_by_default)
                .open(forced)
                .suffix(&count, None)
                .show(ui, |ui| {
                    let mut picked = None;
                    for row in rows {
                        picked = picked.or(row_ui(ui, &c, &row));
                    }
                    picked
                })
                .flatten();
            action = action.or(picked);
        }
        SessionListResponse {
            action,
            dragged: c.dragged.into_inner(),
        }
    }
}

/// Id of the row keyed `key` in the list `list`.
pub(super) fn row_id(list: Id, key: &impl Hash) -> Id {
    list.with(("row", egui::util::hash(key)))
}

/// Id under which the row keyed `key` stores whether its children show.
pub(super) fn fold_id(list: Id, key: &impl Hash) -> Id {
    row_id(list, key).with("open")
}

/// Rows matching `query` or holding a matching descendant, minus children of folded rows.
fn visible_rows<'r, 'a, K: Hash + PartialEq, M>(
    ui: &Ui,
    c: &RowCtx<'_, K, M>,
    rows: &'r [SessionRow<'a, K>],
    query: &str,
) -> Vec<Shown<'r, 'a, K>> {
    let depths = tree::normalize(&rows.iter().map(|r| r.depth).collect::<Vec<_>>());
    let ends = tree::subtree_ends(&depths);
    let matched: Vec<bool> = rows
        .iter()
        .map(|r| row_matches(query, &r.title, &r.subtitle))
        .collect();
    let keep: Vec<bool> = (0..rows.len())
        .map(|i| matched[i..ends[i]].iter().any(|&m| m))
        .collect();
    let lively = |r: &SessionRow<'_, K>| {
        c.selected.is_some_and(|k| *k == r.key)
            || c.open.contains(&r.key)
            || matches!(r.status, SessionStatus::Working | SessionStatus::Waiting)
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        if !keep[i] {
            i = ends[i];
            continue;
        }
        let row = &rows[i];
        let children = (i + 1..ends[i])
            .filter(|&j| depths[j] == depths[i] + 1 && keep[j])
            .count() as u32;
        let open = children > 0
            && (!query.is_empty()
                || ui
                    .data(|d| d.get_temp::<bool>(fold_id(c.id, &row.key)))
                    .unwrap_or_else(|| rows[i + 1..ends[i]].iter().any(lively)));
        out.push(Shown {
            row,
            index: i,
            guide: None,
            fold: (children > 0).then_some((children, open)),
        });
        i = if open || children == 0 {
            i + 1
        } else {
            ends[i]
        };
    }
    let nested = depths.iter().any(|&d| d > 0);
    if nested {
        let shown_depths: Vec<u8> = out.iter().map(|s| depths[s.index]).collect();
        for (s, g) in out
            .iter_mut()
            .zip(tree::guides(&tree::normalize(&shown_depths)))
        {
            s.guide = Some(g);
        }
    }
    out
}

/// One row and its context menu.
fn row_ui<K: Clone + Hash + PartialEq, M: Clone>(
    ui: &mut Ui,
    c: &RowCtx<'_, K, M>,
    shown: &Shown<'_, '_, K>,
) -> Option<SessionListAction<K, M>> {
    let row = shown.row;
    let drag = c
        .drag
        .filter(|_| c.row_draggable.is_none_or(|can| can(&row.key)));
    let time = row.updated.map(|at| c.format.label(at, c.now));
    let mut item = SessionItem::new(&row.title)
        .subtitle(&row.subtitle)
        .status(row.status)
        .unread(row.unread)
        .selected(c.selected.is_some_and(|k| *k == row.key))
        .open(c.open.contains(&row.key))
        .draggable(drag.is_some())
        .collapsed(c.icon_only)
        .id(row_id(c.id, &row.key));
    if let Some(time) = &time {
        item = item.updated(time);
    }
    if let Some((text, tone)) = row.kind.badge() {
        item = item.badge(text, tone);
    }
    if let Some(guide) = shown.guide {
        item = item.tree(guide);
    }
    if let Some((count, open)) = shown.fold {
        item = item.fold(Fold {
            count,
            open,
            noun: c.child_noun,
        });
    }
    let parts = item.show_parts(ui);
    if let (Some(fold), Some((_, open))) = (&parts.fold, shown.fold)
        && fold.clicked()
    {
        ui.data_mut(|d| d.insert_temp(fold_id(c.id, &row.key), !open));
    }
    let response = parts.row;
    let mut action = response
        .clicked()
        .then(|| SessionListAction::Open(row.key.clone()));
    if let Some(set) = drag {
        let (started, active) = row_drag(ui, &response, parts.fold.as_ref());
        if started {
            set(ui.ctx(), &row.key);
            let first = c.dragged.take().or_else(|| Some(row.key.clone()));
            c.dragged.set(first);
        }
        if active {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            paint_drag_ghost(ui, response.id, &row.title, row.status);
        }
    }
    let entries: Vec<(&MenuEntry<'_, M>, bool)> = c
        .row_menu
        .iter()
        .filter_map(|entry| {
            match c
                .row_menu_state
                .map_or(MenuEntryState::Shown, |f| f(&row.key, &entry.id))
            {
                MenuEntryState::Shown => Some((entry, true)),
                MenuEntryState::Disabled => Some((entry, false)),
                MenuEntryState::Hidden => None,
            }
        })
        .collect();
    if !c.mention_entry && entries.is_empty() {
        return action;
    }
    response.context_menu(|ui| {
        if c.mention_entry {
            let icons = ChatIcons::get(ui.ctx());
            if menu_item(ui, icons.mention, "Mention in chat").clicked() {
                action = Some(SessionListAction::MentionInChat(row.key.clone()));
            }
            if !entries.is_empty() {
                menu_separator(ui);
            }
        }
        for (entry, enabled) in &entries {
            let clicked = MenuItem::new(&entry.label)
                .icon(entry.icon)
                .danger(entry.danger)
                .enabled(*enabled)
                .show(ui)
                .clicked();
            if clicked {
                action = Some(SessionListAction::Menu {
                    key: row.key.clone(),
                    item: entry.id.clone(),
                });
            }
        }
    });
    action
}

/// Whether a drag of the row `response` began this frame, and whether one is under way; a drag starts once per press, when the pointer moves past the click distance from a press outside the `fold` chip.
fn row_drag(ui: &Ui, response: &Response, fold: Option<&Response>) -> (bool, bool) {
    let max_click = ui.ctx().options(|o| o.input_options.max_click_dist);
    let (origin, moved) = ui.input(|i| {
        let moved = i
            .pointer
            .total_drag_delta()
            .is_some_and(|d| d.length() > max_click);
        (i.pointer.press_origin(), moved)
    });
    let sent_id = response.id.with("drag_sent");
    let dragging = response.dragged_by(PointerButton::Primary);
    let sent = dragging && ui.data(|d| d.get_temp::<bool>(sent_id)).unwrap_or(false);
    let on_fold = fold.is_some_and(|f| origin.is_some_and(|p| f.rect.contains(p)));
    let started = dragging && !sent && moved && !on_fold;
    if started {
        ui.data_mut(|d| d.insert_temp(sent_id, true));
    } else if !dragging {
        ui.data_mut(|d| d.remove::<bool>(sent_id));
    }
    (started, sent || started)
}

/// What the new-session button produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewSession<T> {
    /// The main button.
    Default,
    /// An entry of its menu.
    Item(T),
}

/// A primary button with a menu of session templates.
pub struct NewSessionButton<'a, T> {
    pub label: CowStr<'a>,
    pub items: &'a [PaletteItem<'a, T>],
}

impl<'a, T: Clone> NewSessionButton<'a, T> {
    pub fn new(label: impl Into<CowStr<'a>>, items: &'a [PaletteItem<'a, T>]) -> Self {
        Self {
            label: label.into(),
            items,
        }
    }

    pub fn show(self, ui: &mut Ui) -> Option<NewSession<T>> {
        let (_, m) = kit(ui);
        let icons = ChatIcons::get(ui.ctx());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = (m.gap.x / 4.0).round();
            let main = TextButton::new(&self.label)
                .icon(icons.plus)
                .kind(ButtonKind::Primary)
                .prominent(true)
                .show(ui);
            let mut out = main.clicked().then_some(NewSession::Default);
            if self.items.is_empty() {
                return out;
            }
            let caret = TextButton::new("")
                .icon(icons.chevron_down)
                .kind(ButtonKind::Primary)
                .prominent(true)
                .show(ui)
                .on_hover_text("More session types");
            let picked = popup_menu(&caret, false, |ui| template_rows(ui, self.items)).flatten();
            out = out.or(picked.map(NewSession::Item));
            out
        })
        .inner
    }
}

/// Template rows grouped under their section labels; returns the picked id.
fn template_rows<T: Clone>(ui: &mut Ui, items: &[PaletteItem<'_, T>]) -> Option<T> {
    let mut picked = None;
    let mut section = None;
    for item in items {
        if section != Some(item.section) {
            if section.is_some() {
                menu_separator(ui);
            }
            if !item.section.is_empty() {
                section_label(ui, item.section);
            }
            section = Some(item.section);
        }
        let row = MenuItem::new(item.title).icon(item.icon).show(ui);
        let row = if item.detail.is_empty() {
            row
        } else {
            row.on_hover_text(item.detail)
        };
        if row.clicked() {
            picked = Some(item.id.clone());
        }
    }
    picked
}
