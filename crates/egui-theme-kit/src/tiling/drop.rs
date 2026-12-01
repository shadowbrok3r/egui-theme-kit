//! Drops onto panes from outside the tree: the pane and side under the pointer, the preview and the release.

use std::any::Any;
use std::sync::Arc;

use egui::{
    CursorIcon, DragAndDrop, Id, LayerId, NumExt as _, Order, Painter, Pos2, Rect, StrokeKind, Ui,
};
use egui_tiles::{LinearDir, Tile, TileId, Tree};

use super::TilesStyle;

/// Where on a pane a drop lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    /// The pane itself.
    Center,
}

impl Side {
    /// Direction of the split this side makes; none for the centre.
    pub fn dir(self) -> Option<LinearDir> {
        match self {
            Self::Left | Self::Right => Some(LinearDir::Horizontal),
            Self::Top | Self::Bottom => Some(LinearDir::Vertical),
            Self::Center => None,
        }
    }

    /// Whether the new pane goes before the target.
    pub fn before(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

/// Which parts of a pane take drops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropOptions {
    /// Share of a pane's width or height, from each edge, that splits it.
    pub edge: f32,
    /// Whether the middle of a pane is a target of its own.
    pub center: bool,
    /// Smallest half a split may leave; a pane too small on one axis offers the other.
    pub min_half: f32,
}

impl Default for DropOptions {
    fn default() -> Self {
        Self {
            edge: 0.3,
            center: false,
            min_half: 0.0,
        }
    }
}

/// A pane under the pointer and the drop that would land on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropTarget {
    pub tile: TileId,
    pub side: Side,
    /// Screen rect of the pane.
    pub pane: Rect,
    /// Where the dropped pane would go.
    pub preview: Rect,
}

/// A pane moved by a kit pane drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaneDrag {
    pub tree: Id,
    pub tile: TileId,
}

/// The edge of `rect` nearest `pos`, or the centre when allowed and `pos` is clear of the edges.
pub fn side_at(rect: Rect, pos: Pos2, options: &DropOptions) -> Side {
    let u = ((pos.x - rect.left()) / rect.width().at_least(1.0)).clamp(0.0, 1.0);
    let v = ((pos.y - rect.top()) / rect.height().at_least(1.0)).clamp(0.0, 1.0);
    let edges = [
        (u, Side::Left),
        (1.0 - u, Side::Right),
        (v, Side::Top),
        (1.0 - v, Side::Bottom),
    ];
    let (near, side) = edges
        .into_iter()
        .fold((f32::INFINITY, Side::Center), |best, e| {
            if e.0 < best.0 { e } else { best }
        });
    if options.center && near > options.edge {
        Side::Center
    } else {
        side
    }
}

/// The half of `rect` a pane dropped on `side` takes; all of it for the centre.
pub fn preview_rect(rect: Rect, side: Side) -> Rect {
    match side {
        Side::Left => rect.split_left_right_at_fraction(0.5).0,
        Side::Right => rect.split_left_right_at_fraction(0.5).1,
        Side::Top => rect.split_top_bottom_at_fraction(0.5).0,
        Side::Bottom => rect.split_top_bottom_at_fraction(0.5).1,
        Side::Center => rect,
    }
}

/// `side`, or the nearer side of the other axis when `rect` cannot split along it.
fn fit(side: Side, rect: Rect, pos: Pos2, min_half: f32) -> Option<Side> {
    let fits = |dir| match dir {
        LinearDir::Horizontal => rect.width() * 0.5 >= min_half,
        LinearDir::Vertical => rect.height() * 0.5 >= min_half,
    };
    match side.dir() {
        None => Some(side),
        Some(dir) if fits(dir) => Some(side),
        Some(LinearDir::Horizontal) if fits(LinearDir::Vertical) => {
            Some(if pos.y < rect.center().y {
                Side::Top
            } else {
                Side::Bottom
            })
        }
        Some(LinearDir::Vertical) if fits(LinearDir::Horizontal) => {
            Some(if pos.x < rect.center().x {
                Side::Left
            } else {
                Side::Right
            })
        }
        Some(_) => None,
    }
}

/// The pane `tree` laid out under `pos` and the drop that would land on it; half the gap counts toward each pane.
pub fn drop_target<P>(
    tree: &Tree<P>,
    pos: Pos2,
    gap: f32,
    options: &DropOptions,
) -> Option<DropTarget> {
    let (tile, pane) = tree
        .active_tiles()
        .into_iter()
        .filter(|&id| matches!(tree.tiles.get(id), Some(Tile::Pane(_))))
        .filter_map(|id| Some((id, tree.tiles.rect(id)?)))
        .find(|(_, rect)| rect.expand(gap * 0.5).contains(pos))?;
    let side = fit(side_at(pane, pos, options), pane, pos, options.min_half)?;
    Some(DropTarget {
        tile,
        side,
        pane,
        preview: preview_rect(pane, side),
    })
}

/// Paints a drop preview over `preview`, outlining `outline` when given.
pub fn paint_drop_preview(
    painter: &Painter,
    style: &TilesStyle,
    outline: Option<Rect>,
    preview: Rect,
) {
    if let Some(outline) = outline {
        painter.rect_stroke(
            outline,
            style.drop_radius,
            style.drop_stroke,
            StrokeKind::Inside,
        );
    }
    painter.rect(
        preview,
        style.drop_radius,
        style.drop_fill,
        style.drop_stroke,
        StrokeKind::Inside,
    );
}

fn smooth_id(tree: Id) -> Id {
    tree.with("egui_theme_kit.tiling.drop_preview")
}

/// `rect` eased toward from the preview of the previous frame.
fn smooth(ui: &Ui, tree: Id, rect: Rect) -> Rect {
    let id = smooth_id(tree);
    let dt = ui.input(|i| i.stable_dt).at_most(0.1);
    let t = egui::emath::exponential_smooth_factor(0.9, 0.05, dt);
    let (out, moving) = ui.data_mut(|d| {
        let r: &mut Rect = d.get_temp_mut_or(id, rect);
        *r = r.lerp_towards(&rect, t);
        let moving = r.min.distance(rect.min) + r.max.distance(rect.max) >= 0.5;
        if !moving {
            *r = rect;
        }
        (*r, moving)
    });
    if moving {
        ui.ctx().request_repaint();
    }
    out
}

/// While a `T` is dragged over a pane of `tree` that `accepts` it, paints the preview; returns the payload and its target on release.
pub fn accept_drop<T, P>(
    ui: &Ui,
    tree: &Tree<P>,
    style: &TilesStyle,
    options: &DropOptions,
    accepts: impl Fn(&T, &DropTarget) -> bool,
) -> Option<(Arc<T>, DropTarget)>
where
    T: Any + Send + Sync,
{
    let payload = DragAndDrop::payload::<T>(ui.ctx())?;
    let target = ui
        .input(|i| i.pointer.interact_pos())
        .filter(|&pos| ui.ctx().layer_id_at(pos) == Some(ui.layer_id()))
        .and_then(|pos| drop_target(tree, pos, style.gap, options))
        .filter(|t| accepts(&payload, t));
    let Some(target) = target else {
        ui.data_mut(|d| d.remove::<Rect>(smooth_id(tree.id())));
        return None;
    };
    let layer = LayerId::new(
        Order::Foreground,
        tree.id().with("egui_theme_kit.tiling.drop"),
    );
    let painter = ui.ctx().layer_painter(layer).with_clip_rect(ui.clip_rect());
    let preview = smooth(ui, tree.id(), target.preview);
    paint_drop_preview(&painter, style, Some(target.pane), preview);
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    if !ui.input(|i| i.pointer.any_released()) {
        return None;
    }
    ui.data_mut(|d| d.remove::<Rect>(smooth_id(tree.id())));
    DragAndDrop::take_payload::<T>(ui.ctx()).map(|p| (p, target))
}
