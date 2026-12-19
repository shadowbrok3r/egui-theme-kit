//! The egui_tiles behavior that paints kit chrome and hands pane contents to the app.

use egui::{
    Align2, Color32, DragAndDrop, Frame, Id, Order, Painter, Rect, Stroke, StrokeKind, Style, Ui,
    UiBuilder, Visuals, WidgetText,
};
use egui_tiles::{
    Behavior, EditAction, SimplificationOptions, TabState, Tabs, TileId, Tiles, Tree,
    UiResponse,
};

use super::{
    DropOptions, DropTarget, PaneDrag, SPLIT, Side, TilesStyle, accept_drop, close_pane,
    move_beside, paint_drop_preview, pane_count,
};

/// What a pane asks for after drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneAction {
    #[default]
    None,
    /// Starts moving the pane.
    DragStarted,
    /// Closes the pane after the frame.
    Close,
}

/// The app side of a kit tile tree.
pub trait PaneHost<P> {
    /// Draws `pane` into `ui`, which spans the pane.
    fn pane_ui(&mut self, ui: &mut Ui, tile: TileId, pane: &mut P) -> PaneAction;

    /// Title for tabs, drag ghosts and screen readers.
    fn title(&mut self, pane: &P) -> WidgetText;

    /// Scope of the pane's widget state, unique among the panes drawn this frame; the tile's own when `None`.
    fn scope(&mut self, _tile: TileId, _pane: &P) -> Option<Id> {
        None
    }

    /// Whether `pane` stays in the tree; `false` drops it on the next frame.
    fn retain(&mut self, _pane: &P) -> bool {
        true
    }

    /// Whether the tab of a stacked `pane` shows a close button.
    fn closable(&self, _pane: &P) -> bool {
        false
    }

    /// Called for every resize, drop and tab change egui_tiles makes.
    fn on_edit(&mut self, _action: EditAction) {}
}

/// How a kit tile tree behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TilesOptions {
    /// Chrome; resolved from the tokens each frame when `None`.
    pub style: Option<TilesStyle>,
    /// Pane outlined while several show.
    pub focused: Option<TileId>,
    /// Whether `PaneAction::DragStarted` starts a kit pane drag while several panes show.
    pub move_panes: bool,
    /// Whether egui_tiles runs its own tile drags, which can stack panes into tabs.
    pub tile_drags: bool,
    /// Clean-up rules applied each frame.
    pub simplification: SimplificationOptions,
    /// Drop zones of kit pane drags.
    pub drop: DropOptions,
}

impl Default for TilesOptions {
    fn default() -> Self {
        Self {
            style: None,
            focused: None,
            move_panes: true,
            tile_drags: false,
            simplification: SPLIT,
            drop: DropOptions::default(),
        }
    }
}

/// What happened in one frame of a kit tile tree.
#[derive(Debug)]
pub struct TilesResponse<P> {
    /// Pane the pointer pressed this frame.
    pub pressed: Option<TileId>,
    /// Panes closed this frame, with their values.
    pub closed: Vec<(TileId, P)>,
    /// Pane moved by a kit pane drag, and where it landed.
    pub moved: Option<(TileId, DropTarget)>,
    /// Whether egui_tiles resized, dropped or switched anything.
    pub edited: bool,
}

/// egui_tiles behavior with kit chrome; pane contents come from `host`.
pub struct KitBehavior<'a, H> {
    host: &'a mut H,
    style: TilesStyle,
    options: TilesOptions,
    tree: Id,
    several: bool,
    pressed: Option<TileId>,
    close: Vec<TileId>,
    drag: Option<TileId>,
    edited: bool,
}

impl<'a, H> KitBehavior<'a, H> {
    /// A behavior for the tree `tree_id` that paints with `style`.
    pub fn new(host: &'a mut H, style: TilesStyle, options: TilesOptions, tree_id: Id) -> Self {
        Self {
            host,
            style,
            options,
            tree: tree_id,
            several: true,
            pressed: None,
            close: Vec::new(),
            drag: None,
            edited: false,
        }
    }

    /// Paints pane fills and the focus outline, and starts pane drags, only when `several` panes show.
    pub fn several(mut self, several: bool) -> Self {
        self.several = several;
        self
    }
}

/// A pill holding `title`.
fn ghost(ui: &mut Ui, style: &TilesStyle, title: WidgetText) {
    Frame::new()
        .fill(style.ghost_fill)
        .stroke(style.ghost_stroke)
        .corner_radius(style.ghost_radius)
        .inner_margin(style.ghost_margin)
        .show(ui, |ui| ui.label(title));
}

impl<P, H: PaneHost<P>> Behavior<P> for KitBehavior<'_, H> {
    fn pane_ui(&mut self, ui: &mut Ui, tile: TileId, pane: &mut P) -> UiResponse {
        let rect = ui.max_rect();
        if self.several && self.style.pane_fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, self.style.pane_radius, self.style.pane_fill);
        }
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(rect) {
            self.pressed = Some(tile);
        }
        let scope = self
            .host
            .scope(tile, pane)
            .unwrap_or_else(|| self.tree.with(("egui_theme_kit.tiling.pane", tile)));
        let host = &mut *self.host;
        let action = ui
            .scope_builder(UiBuilder::new().scope_id(scope), |ui| {
                host.pane_ui(ui, tile, pane)
            })
            .inner;
        match action {
            PaneAction::None => UiResponse::None,
            PaneAction::Close => {
                self.close.push(tile);
                UiResponse::None
            }
            PaneAction::DragStarted if self.options.tile_drags => UiResponse::DragStarted,
            PaneAction::DragStarted => {
                if self.options.move_panes && self.several {
                    self.drag = Some(tile);
                }
                UiResponse::None
            }
        }
    }

    fn tab_title_for_pane(&mut self, pane: &P) -> WidgetText {
        self.host.title(pane)
    }

    fn is_tab_closable(&self, tiles: &Tiles<P>, tile: TileId) -> bool {
        tiles
            .get_pane(&tile)
            .is_some_and(|pane| self.host.closable(pane))
    }

    fn on_tab_close(&mut self, _tiles: &mut Tiles<P>, tile: TileId) -> bool {
        self.close.push(tile);
        false
    }

    fn close_button_outer_size(&self) -> f32 {
        self.style.close_size
    }

    fn drag_ui(&mut self, tiles: &Tiles<P>, ui: &mut Ui, tile: TileId) {
        let title = self.tab_title_for_tile(tiles, tile);
        ghost(ui, &self.style, title);
    }

    fn retain_pane(&mut self, pane: &P) -> bool {
        self.host.retain(pane)
    }

    fn tab_bar_height(&self, _style: &Style) -> f32 {
        self.style.tab_bar_h
    }

    fn is_tab_bar_visible(&self, _tile: TileId, tabs: &Tabs) -> bool {
        tabs.children.len() > 1
    }

    fn gap_width(&self, _style: &Style) -> f32 {
        self.style.gap
    }

    fn min_size(&self) -> f32 {
        self.style.min_pane
    }

    fn dragged_overlay_color(&self, _visuals: &Visuals) -> Color32 {
        self.style.dragged_cover
    }

    fn simplification_options(&self) -> SimplificationOptions {
        self.options.simplification
    }

    fn paint_on_top_of_tile(&self, painter: &Painter, _style: &Style, tile: TileId, rect: Rect) {
        if self.several && self.options.focused == Some(tile) {
            painter.rect_stroke(
                rect,
                self.style.pane_radius,
                self.style.focus,
                StrokeKind::Inside,
            );
        }
    }

    fn resize_stroke(&self, _ui: &Ui, _resize_id: Id, state: egui::HighlightState) -> Stroke {
        match state {
            egui::HighlightState::Idle => self.style.divider,
            egui::HighlightState::Hovered => self.style.divider_hovered,
            egui::HighlightState::Active => self.style.divider_dragged,
        }
    }

    fn tab_title_spacing(&self, _visuals: &Visuals) -> f32 {
        self.style.tab_pad_x
    }

    fn tab_bar_color(&self, _visuals: &Visuals) -> Color32 {
        self.style.tab_bar_fill
    }

    fn tab_bg_color(
        &self,
        _v: &Visuals,
        _t: &Tiles<P>,
        _tile: TileId,
        state: &TabState,
    ) -> Color32 {
        if state.active {
            self.style.tab_fill
        } else {
            Color32::TRANSPARENT
        }
    }

    fn tab_outline_stroke(
        &self,
        _v: &Visuals,
        _t: &Tiles<P>,
        _tile: TileId,
        state: &TabState,
    ) -> Stroke {
        if state.active {
            self.style.tab_stroke
        } else {
            Stroke::NONE
        }
    }

    fn tab_text_color(
        &self,
        _v: &Visuals,
        _t: &Tiles<P>,
        _tile: TileId,
        state: &TabState,
    ) -> Color32 {
        if state.active {
            self.style.tab_text_active
        } else {
            self.style.tab_text
        }
    }

    fn drag_preview_stroke(&self, _visuals: &Visuals) -> Stroke {
        self.style.drop_stroke
    }

    fn drag_preview_color(&self, _visuals: &Visuals) -> Color32 {
        self.style.drop_fill
    }

    fn paint_drag_preview(
        &self,
        _visuals: &Visuals,
        painter: &Painter,
        parent_rect: Option<Rect>,
        preview_rect: Rect,
    ) {
        paint_drop_preview(painter, &self.style, parent_rect, preview_rect);
    }

    fn is_tile_draggable(&self, _tiles: &Tiles<P>, _tile: TileId) -> bool {
        self.options.tile_drags
    }

    fn cycle_tabs_with_keyboard(&self) -> bool {
        false
    }

    fn on_edit(&mut self, action: EditAction) {
        self.edited = true;
        self.host.on_edit(action);
    }
}

/// Draws `tree` with kit chrome, then applies the closes and pane drags of the frame, repainting when they change it.
pub fn show<P, H: PaneHost<P>>(
    ui: &mut Ui,
    tree: &mut Tree<P>,
    host: &mut H,
    options: &TilesOptions,
) -> TilesResponse<P> {
    let style = options
        .style
        .unwrap_or_else(|| TilesStyle::from_ctx(ui.ctx()));
    let several = pane_count(tree) > 1;
    let mut behavior = KitBehavior::new(host, style, *options, tree.id()).several(several);
    tree.ui(&mut behavior, ui);
    let KitBehavior {
        pressed,
        close,
        drag,
        edited,
        ..
    } = behavior;
    if let Some(tile) = drag {
        DragAndDrop::set_payload(
            ui.ctx(),
            PaneDrag {
                tree: tree.id(),
                tile,
            },
        );
    }
    let moved = pane_drag(ui, tree, host, &style, options);
    let closed: Vec<(TileId, P)> = close
        .into_iter()
        .filter_map(|tile| Some((tile, close_pane(tree, tile, &options.simplification)?)))
        .collect();
    if moved.is_some() || !closed.is_empty() {
        ui.ctx().request_repaint();
    }
    TilesResponse {
        pressed,
        closed,
        moved,
        edited,
    }
}

/// Follows a kit pane drag over `tree` with a cover, a ghost and a preview, and moves the pane on release.
fn pane_drag<P, H: PaneHost<P>>(
    ui: &Ui,
    tree: &mut Tree<P>,
    host: &mut H,
    style: &TilesStyle,
    options: &TilesOptions,
) -> Option<(TileId, DropTarget)> {
    let drag = *DragAndDrop::payload::<PaneDrag>(ui.ctx())?;
    if drag.tree != tree.id() {
        return None;
    }
    if let Some(rect) = tree.tiles.rect(drag.tile) {
        ui.painter()
            .rect_filled(rect, style.pane_radius, style.dragged_cover);
    }
    if let (Some(pos), Some(pane)) = (
        ui.input(|i| i.pointer.interact_pos()),
        tree.tiles.get_pane(&drag.tile),
    ) {
        let title = host.title(pane);
        egui::Area::new(tree.id().with("egui_theme_kit.tiling.ghost"))
            .order(Order::Tooltip)
            .pivot(Align2::CENTER_CENTER)
            .current_pos(pos)
            .interactable(false)
            .show(ui.ctx(), |ui| ghost(ui, style, title));
    }
    let (_, target) = accept_drop::<PaneDrag, P>(ui, tree, style, &options.drop, |d, t| {
        t.tile != d.tile && t.side != Side::Center
    })?;
    move_beside(
        tree,
        drag.tile,
        target.tile,
        target.side,
        0.5,
        &options.simplification,
    )
    .then_some((drag.tile, target))
}
