//! A two-line session row: status dot, title and updated time over the subtitle and badges.

use egui::{
    Color32, CursorIcon, Id, LayerId, Order, Rect, Response, Role, Sense, Stroke, StrokeKind,
    TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::parts::{TOUCH_MIN, count_fill, paint_count, touch};
use super::tree::TreeGuide;
use crate::chat::icons::ChatIcons;
use crate::chat::palette::ChatPalette;
use crate::chat::surface::SurfaceKind;
use crate::chat::types::{SessionStatus, Tone};
use crate::controls::{
    State, StatusDot, count_badge, elided, focus_ring, kit, medium_font_sized, paint_box,
    semibold_font_sized, state_of, text_galley, whole,
};

/// Inset of a row's content from its edges.
const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 6.0;
/// Gap between the two lines.
const LINE_GAP: f32 = 2.0;
/// Gap between the dot slot and the text, and between trailing parts.
const GAP: f32 = 8.0;
/// Width of the selected row's accent bar.
const ACCENT_W: f32 = 3.0;
/// Inset of the accent bar from the row's top and bottom.
const ACCENT_INSET_Y: f32 = 8.0;
/// Seconds the selection wash and accent bar take to settle.
const FADE_SECS: f32 = 0.14;
/// Shortest two-line row on a touch screen.
const TOUCH_ROW_H: f32 = 56.0;
/// Dot diameter of a collapsed row.
const COLLAPSED_DOT: f32 = 10.0;
/// Text size of a badge chip.
const BADGE_PT: f32 = 10.5;
/// Horizontal padding inside a badge chip.
const BADGE_PAD_X: f32 = 5.0;
/// Opacity of a badge chip's fill and edge.
const BADGE_FILL: f32 = 0.16;
const BADGE_EDGE: f32 = 0.55;
/// Width and opacity of tree connector lines.
const TREE_STROKE: f32 = 1.0;
const TREE_ALPHA: f32 = 0.7;
/// Gap between a connector and the dot it points at.
const TREE_GAP: f32 = 2.0;
/// Shortest fold-chip hit target on a pointer screen.
const FOLD_HIT_H: f32 = 24.0;
/// Opacity of the accent bar of a row open elsewhere.
const OPEN_ALPHA: f32 = 0.45;
/// Accessible description of a row open elsewhere.
const OPEN_NOTE: &str = "Open in a pane";
/// Widest title a dragged row's pill shows.
const GHOST_MAX_W: f32 = 260.0;
/// Offset of a dragged row's pill from the pointer.
const GHOST_OFFSET: Vec2 = Vec2::new(14.0, 10.0);

/// A parent row's fold chip: how many children it has and whether they show.
#[derive(Clone, Copy, Debug)]
pub struct Fold<'a> {
    pub count: u32,
    pub open: bool,
    /// Singular and plural names of a child, for the chip's accessible label.
    pub noun: (&'a str, &'a str),
}

impl Fold<'_> {
    /// Accessible label of the chip.
    pub fn label(&self) -> String {
        let verb = if self.open { "Hide" } else { "Show" };
        let noun = if self.count == 1 {
            self.noun.0
        } else {
            self.noun.1
        };
        format!("{verb} {} {noun}", self.count)
    }
}

/// The row's response, and its fold chip's when it has one.
pub struct SessionItemResponse {
    pub row: Response,
    pub fold: Option<Response>,
}

/// A two-line session row, or its status dot alone when collapsed.
#[must_use = "call `show` to draw the row"]
pub struct SessionItem<'a> {
    title: &'a str,
    subtitle: &'a str,
    status: SessionStatus,
    updated: Option<&'a str>,
    unread: u32,
    badge: Option<(&'a str, Tone)>,
    selected: bool,
    open: bool,
    draggable: bool,
    collapsed: bool,
    id: Option<Id>,
    tree: Option<TreeGuide>,
    fold: Option<Fold<'a>>,
}

impl<'a> SessionItem<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            subtitle: "",
            status: SessionStatus::Idle,
            updated: None,
            unread: 0,
            badge: None,
            selected: false,
            open: false,
            draggable: false,
            collapsed: false,
            id: None,
            tree: None,
            fold: None,
        }
    }

    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
        self
    }

    pub fn status(mut self, status: SessionStatus) -> Self {
        self.status = status;
        self
    }

    /// The last-update label shown after the title.
    pub fn updated(mut self, label: &'a str) -> Self {
        self.updated = Some(label);
        self
    }

    /// Unread count pill; zero draws nothing.
    pub fn unread(mut self, count: u32) -> Self {
        self.unread = count;
        self
    }

    /// A small text chip tinted `tone` after the subtitle.
    pub fn badge(mut self, text: &'a str, tone: Tone) -> Self {
        self.badge = Some((text, tone));
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Marks a row open elsewhere, such as in a split pane, with a faint accent bar.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Senses drags as well as clicks.
    pub fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    /// The status dot alone, with the title as its tooltip and the unread count on its corner.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// A fixed widget id in place of an automatic one.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Indents the row to its tree level and draws its connectors.
    pub fn tree(mut self, guide: TreeGuide) -> Self {
        self.tree = Some(guide);
        self
    }

    /// Adds a chip that shows or hides the row's children.
    pub fn fold(mut self, fold: Fold<'a>) -> Self {
        self.fold = Some(fold);
        self
    }

    /// Height of a two-line row at the current density and text size.
    pub fn height(ui: &Ui) -> f32 {
        let title = ui.text_style_height(&TextStyle::Body);
        let subtitle = ui.text_style_height(&TextStyle::Small);
        let h = (title + LINE_GAP + subtitle + 2.0 * PAD_Y).ceil();
        if touch(ui) { h.max(TOUCH_ROW_H) } else { h }
    }

    /// Side of a collapsed row.
    pub fn collapsed_side(ui: &Ui) -> f32 {
        let (_, m) = kit(ui);
        let side = m.button_h + 4.0;
        if touch(ui) { side.max(TOUCH_MIN) } else { side }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        self.show_parts(ui).row
    }

    /// Draws the row and returns its response and its fold chip's.
    pub fn show_parts(self, ui: &mut Ui) -> SessionItemResponse {
        let size = if self.collapsed {
            Vec2::splat(Self::collapsed_side(ui))
        } else {
            vec2(ui.available_width(), Self::height(ui))
        };
        let (auto, rect) = ui.allocate_space(size);
        let id = self.id.unwrap_or(auto);
        let sense = if self.draggable {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let response = ui.interact(rect, id, sense);
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, ui.is_enabled(), self.selected, self.title)
        });
        if self.open {
            ui.ctx()
                .accesskit_node_builder(id, |node| node.set_description(OPEN_NOTE));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let fold = self.fold.filter(|_| !self.collapsed).map(|f| {
            let chip = fold_chip_rect(ui, rect, &f);
            let hit_h = if touch(ui) { TOUCH_MIN } else { FOLD_HIT_H };
            let hit = Rect::from_center_size(
                chip.center(),
                vec2(chip.width() + GAP, hit_h.max(chip.height())),
            )
            .intersect(rect);
            let r = ui.interact(hit, id.with("fold"), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), f.label()));
            (chip, r.on_hover_cursor(CursorIcon::PointingHand))
        });
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, &response, fold.as_ref());
        }
        let row = if self.collapsed && !self.title.is_empty() {
            response.on_hover_text(self.title)
        } else {
            response
        };
        SessionItemResponse {
            row,
            fold: fold.map(|(_, r)| r),
        }
    }

    fn paint(&self, ui: &Ui, rect: Rect, response: &Response, fold: Option<&(Rect, Response)>) {
        let (t, _) = kit(ui);
        let p = ChatPalette::of(ui);
        let (state, focused) = state_of(ui, response);
        let under = match state {
            State::Rest => Color32::TRANSPARENT,
            State::Hovered => t.hover,
            State::Pressed => t.pressed,
        };
        ui.painter().rect_filled(rect, p.radius_card, under);
        let how = ui
            .ctx()
            .animate_bool_with_time(response.id, self.selected, FADE_SECS);
        let full = rect.height() - 2.0 * ACCENT_INSET_Y;
        let bar = |share: f32| {
            Rect::from_center_size(
                pos2(rect.left() + ACCENT_W / 2.0, rect.center().y),
                vec2(ACCENT_W, (full * share).max(ACCENT_W)),
            )
        };
        if self.open && how < 1.0 {
            let ink = p.accent.gamma_multiply(OPEN_ALPHA * (1.0 - how));
            ui.painter().rect_filled(bar(1.0), ACCENT_W / 2.0, ink);
        }
        if how > 0.0 {
            ui.painter()
                .rect_filled(rect, p.radius_card, p.accent_soft.gamma_multiply(how));
            ui.painter()
                .rect_filled(bar(how), ACCENT_W / 2.0, p.accent.gamma_multiply(how));
        }
        if self.collapsed {
            self.paint_collapsed(ui, rect, &p);
        } else {
            if let Some(guide) = self.tree {
                self.paint_tree(ui, rect, guide, &p);
            }
            if let (Some(f), Some((chip, r))) = (self.fold, fold) {
                paint_fold(ui, *chip, r, &f, &p);
            }
            self.paint_lines(ui, rect, &p, fold.map(|(chip, _)| *chip));
        }
        if focused {
            focus_ring(ui, rect, p.radius_card, &t);
        }
    }

    fn dot(&self, p: &ChatPalette) -> StatusDot<'static> {
        StatusDot::new(self.status.tone().color(p)).pulse(self.status == SessionStatus::Working)
    }

    fn paint_collapsed(&self, ui: &Ui, rect: Rect, p: &ChatPalette) {
        let dot = self.dot(p).diameter(COLLAPSED_DOT);
        dot.paint(ui, rect.center());
        if self.unread > 0 {
            let slot = Rect::from_center_size(rect.center(), Vec2::splat(dot.side()));
            count_badge(ui, slot, self.unread as usize, p.accent);
        }
    }

    /// Paints the `tree` connectors of a row at `guide`'s level.
    fn paint_tree(&self, ui: &Ui, rect: Rect, guide: TreeGuide, p: &ChatPalette) {
        let painter = ui.painter();
        let stroke = Stroke::new(TREE_STROKE, p.text_faint.gamma_multiply(TREE_ALPHA));
        let column = |level: u8| painter.round_to_pixel_center(tree_column(ui, rect, level));
        let (title_cy, _) = line_centers(ui, rect);
        let mid = painter.round_to_pixel_center(title_cy);
        let top = rect.top() - ui.spacing().item_spacing.y;
        let bottom = rect.bottom();
        let clearance = self.dot(p).side() / 2.0 + TREE_GAP;
        for level in 1..guide.depth {
            if guide.rail(level) {
                painter.vline(column(level), top..=bottom, stroke);
            }
        }
        if guide.depth > 0 {
            let x = column(guide.depth);
            painter.vline(x, top..=if guide.last { mid } else { bottom }, stroke);
            painter.hline(x..=column(guide.depth + 1) - clearance, mid, stroke);
        }
        if guide.parent {
            painter.vline(column(guide.depth + 1), mid + clearance..=bottom, stroke);
        }
    }

    fn paint_lines(&self, ui: &Ui, rect: Rect, p: &ChatPalette, fold: Option<Rect>) {
        let (_, m) = kit(ui);
        let body = TextStyle::Body.resolve(ui.style());
        let small = TextStyle::Small.resolve(ui.style());
        let (title_cy, sub_cy) = line_centers(ui, rect);
        let right = rect.right() - PAD_X;
        let depth = self.tree.map_or(0, |g| g.depth);

        let slot = Rect::from_center_size(
            pos2(tree_column(ui, rect, depth + 1), title_cy),
            Vec2::splat(m.icon_md),
        );
        self.dot(p).paint(ui, slot.center());
        let x = slot.right() + GAP;

        let mut title_right = right;
        if let Some(label) = self.updated.filter(|l| !l.is_empty()) {
            let galley = text_galley(ui, label, small.clone());
            title_right -= galley.size().x;
            let pos = pos2(title_right, (title_cy - galley.size().y / 2.0).round());
            let ink = if self.selected {
                p.soft_faint
            } else {
                p.text_faint
            };
            ui.painter().galley(pos, galley, ink);
            title_right -= GAP;
        }
        let font = if self.selected || self.unread > 0 {
            semibold_font_sized(ui, body.size)
        } else {
            medium_font_sized(ui, body.size)
        };
        let title = elided(ui, self.title, font, (title_right - x).max(1.0));
        let pos = pos2(x, (title_cy - title.size().y / 2.0).round());
        ui.painter().galley(pos, title, p.text);

        let mut sub_right = fold.map_or(right, |chip| chip.left() - GAP / 2.0);
        if self.unread > 0 {
            sub_right = paint_count(
                ui,
                sub_right,
                sub_cy,
                self.unread,
                count_fill(Tone::Accent, p),
            );
            sub_right -= GAP / 2.0;
        }
        if let Some((text, tone)) = self.badge {
            sub_right =
                paint_badge(ui, sub_right, sub_cy, text, tone.color(p), p.radius_chip) - GAP / 2.0;
        }
        if !self.subtitle.is_empty() {
            let galley = elided(ui, self.subtitle, small, (sub_right - x).max(1.0));
            let pos = pos2(x, (sub_cy - galley.size().y / 2.0).round());
            let ink = if self.selected {
                p.soft_dim
            } else {
                p.text_dim
            };
            ui.painter().galley(pos, galley, ink);
        }
    }
}

/// Paints a pill with the status dot and `title` beside the pointer, on a layer above everything, for the widget `id` being dragged; call it every frame of the drag.
pub fn paint_drag_ghost(ui: &Ui, id: Id, title: &str, status: SessionStatus) {
    let Some(pointer) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let (_, m) = kit(ui);
    let p = ChatPalette::of(ui);
    let body = TextStyle::Body.resolve(ui.style());
    let galley = elided(ui, title, medium_font_sized(ui, body.size), GHOST_MAX_W);
    let dot = StatusDot::new(status.tone().color(&p)).diameter(COLLAPSED_DOT);
    let size = vec2(
        whole(m.pad.x + dot.side() + GAP + galley.size().x + m.pad.x),
        m.control_h.max(galley.size().y),
    );
    let rect = Rect::from_min_size((pointer + GHOST_OFFSET).round(), size);
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, id.with("ghost")));
    let (fill, edge, radius) = SurfaceKind::Popup.flat(&p);
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let cy = rect.center().y;
    painter.circle_filled(
        pos2(rect.left() + m.pad.x + dot.side() / 2.0, cy),
        COLLAPSED_DOT / 2.0,
        status.tone().color(&p),
    );
    let x = rect.left() + m.pad.x + dot.side() + GAP;
    painter.galley(
        pos2(x, (cy - galley.size().y / 2.0).round()),
        galley,
        p.text,
    );
}

/// Vertical centres of the title and subtitle lines of a row in `rect`.
fn line_centers(ui: &Ui, rect: Rect) -> (f32, f32) {
    let title_h = ui.text_style_height(&TextStyle::Body);
    let sub_h = ui.text_style_height(&TextStyle::Small);
    let top = (rect.center().y - (title_h + LINE_GAP + sub_h) / 2.0).round();
    (top + title_h / 2.0, top + title_h + LINE_GAP + sub_h / 2.0)
}

/// X of the status dot of rows one level above `level`, where that level's connectors run.
fn tree_column(ui: &Ui, rect: Rect, level: u8) -> f32 {
    let (_, m) = kit(ui);
    let indent = m.icon_md + GAP;
    rect.left() + PAD_X + f32::from(level.max(1) - 1) * indent + m.icon_md / 2.0
}

/// Rect of the fold chip at the right end of the subtitle line.
fn fold_chip_rect(ui: &Ui, rect: Rect, fold: &Fold<'_>) -> Rect {
    let galley = text_galley(ui, &fold.count.to_string(), medium_font_sized(ui, BADGE_PT));
    let icon = galley.size().y;
    let size = vec2(
        whole(icon + galley.size().x + 3.0 * BADGE_PAD_X),
        (galley.size().y + 2.0).ceil(),
    );
    let (_, sub_cy) = line_centers(ui, rect);
    Rect::from_min_size(
        pos2(rect.right() - PAD_X - size.x, sub_cy - size.y / 2.0).round(),
        size,
    )
}

/// Paints the fold chip: a caret pointing right when closed and down when open, then the count.
fn paint_fold(ui: &Ui, chip: Rect, response: &Response, fold: &Fold<'_>, p: &ChatPalette) {
    let (t, _) = kit(ui);
    let (state, focused) = state_of(ui, response);
    let ink = match state {
        State::Rest => p.text_dim,
        State::Hovered | State::Pressed => p.text,
    };
    let fill = match state {
        State::Rest => p.chip_fill,
        State::Hovered => t.hover,
        State::Pressed => t.pressed,
    };
    paint_box(ui, chip, p.radius_chip, fill, p.chip_stroke);
    let galley = text_galley(ui, &fold.count.to_string(), medium_font_sized(ui, BADGE_PT));
    let side = galley.size().y;
    let icon = Rect::from_min_size(
        pos2(chip.left() + BADGE_PAD_X, chip.center().y - side / 2.0).round(),
        Vec2::splat(side),
    );
    let icons = ChatIcons::get(ui.ctx());
    let caret = if fold.open {
        icons.chevron_down
    } else {
        icons.chevron_right
    };
    caret.paint(ui, icon, side, ink);
    let pos = pos2(
        icon.right() + BADGE_PAD_X,
        (chip.center().y - galley.size().y / 2.0).round(),
    );
    ui.painter().galley(pos, galley, ink);
    if focused {
        focus_ring(ui, chip, p.radius_chip, &t);
    }
}

/// Paints a text chip tinted `tone` ending at `right` and centred on `cy`; returns its left edge.
fn paint_badge(ui: &Ui, right: f32, cy: f32, text: &str, tone: Color32, radius: u8) -> f32 {
    let galley = text_galley(ui, text, medium_font_sized(ui, BADGE_PT));
    let size = vec2(
        whole(galley.size().x + 2.0 * BADGE_PAD_X),
        (galley.size().y + 2.0).ceil(),
    );
    let chip = Rect::from_min_size(pos2(right - size.x, cy - size.y / 2.0).round(), size);
    paint_box(
        ui,
        chip,
        radius,
        tone.gamma_multiply(BADGE_FILL),
        tone.gamma_multiply(BADGE_EDGE),
    );
    let pos = (chip.center() - galley.size() / 2.0).round();
    ui.painter().galley(pos, galley, tone);
    chip.left()
}
