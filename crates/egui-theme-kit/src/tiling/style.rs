//! Tile chrome resolved from the published tokens and metrics.

use egui::{Color32, Context, Margin, Stroke};

use crate::{metrics::Metrics, tokens::Tokens};

/// Gap between panes.
const GAP: f32 = 6.0;
/// Width of a divider line while hovered or dragged.
const DIVIDER_W: f32 = 2.0;
/// Narrowest a divider drag leaves a pane.
const MIN_PANE: f32 = 160.0;
/// Padding above and below the tabs of a tab bar.
const TAB_BAR_PAD_Y: f32 = 4.0;
/// Opacity of the drop-target wash.
const DROP_WASH: f32 = 0.22;
/// Opacity of the cover over a dragged pane.
const DRAGGED_COVER: f32 = 0.5;

/// Colours, strokes and sizes a kit tile tree paints with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TilesStyle {
    /// Gap between panes.
    pub gap: f32,
    /// Narrowest a divider drag leaves a pane.
    pub min_pane: f32,
    pub divider: Stroke,
    pub divider_hovered: Stroke,
    pub divider_dragged: Stroke,
    /// Fill under each pane while several show; transparent paints none.
    pub pane_fill: Color32,
    pub pane_radius: u8,
    /// Outline of the focused pane while several show.
    pub focus: Stroke,
    pub drop_fill: Color32,
    pub drop_stroke: Stroke,
    pub drop_radius: u8,
    /// Cover over a pane being dragged.
    pub dragged_cover: Color32,
    pub ghost_fill: Color32,
    pub ghost_stroke: Stroke,
    pub ghost_radius: u8,
    pub ghost_margin: Margin,
    pub tab_bar_h: f32,
    pub tab_bar_fill: Color32,
    pub tab_fill: Color32,
    pub tab_stroke: Stroke,
    pub tab_text: Color32,
    pub tab_text_active: Color32,
    pub tab_pad_x: f32,
    pub close_size: f32,
}

impl TilesStyle {
    /// Flat panes split by hairlines, from the tokens and metrics published on `ctx`.
    pub fn from_ctx(ctx: &Context) -> Self {
        let t = Tokens::get(ctx);
        let m = Metrics::get(ctx);
        Self {
            gap: GAP,
            min_pane: MIN_PANE,
            divider: Stroke::new(1.0, t.separator),
            divider_hovered: Stroke::new(DIVIDER_W, t.primary_border),
            divider_dragged: Stroke::new(DIVIDER_W, t.primary),
            pane_fill: Color32::TRANSPARENT,
            pane_radius: t.radius_md,
            focus: Stroke::new(1.0, t.primary_border),
            drop_fill: t.primary.gamma_multiply(DROP_WASH),
            drop_stroke: Stroke::new(1.0, t.primary_border),
            drop_radius: t.radius_md,
            dragged_cover: t.base.gamma_multiply(DRAGGED_COVER),
            ghost_fill: t.window,
            ghost_stroke: Stroke::new(1.0, t.card_border),
            ghost_radius: t.radius_sm,
            ghost_margin: Margin::from(m.pad),
            tab_bar_h: m.control_h + 2.0 * TAB_BAR_PAD_Y,
            tab_bar_fill: t.raised,
            tab_fill: t.field,
            tab_stroke: Stroke::new(1.0, t.field_border),
            tab_text: t.text_dim,
            tab_text_active: t.text,
            tab_pad_x: m.pad.x,
            close_size: m.icon_sm,
        }
    }

    /// Raised cards on a transparent gutter, like the dock chrome.
    pub fn cards(ctx: &Context) -> Self {
        let t = Tokens::get(ctx);
        Self {
            divider: Stroke::NONE,
            pane_fill: t.raised,
            ..Self::from_ctx(ctx)
        }
    }
}
