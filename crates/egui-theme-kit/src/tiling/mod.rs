//! Split panes on `egui_tiles`: kit chrome from the tokens, drops from outside the tree, and split, move and close helpers.
//!
//! The tree holds small pane keys and the app keeps what they name. [`show`] draws the tree through a
//! [`PaneHost`], runs each pane under the host's stable [`PaneHost::scope`], and reports the pane
//! pressed, the panes closed and the pane moved. A pane that returns [`PaneAction::DragStarted`]
//! moves through side drops only, so panes never stack into tabs. [`accept_drop`], called after
//! [`show`] on the same `Ui`, hands back a payload of any type released on a pane edge or centre,
//! and [`insert_beside`] opens it there.
//!
//! - [`visible_panes`] reads the rects of the last frame; [`panes_in_order`] and [`pane_count`]
//!   read the tree itself, so they also see panes added since.
//! - Edits made outside [`show`] draw on the next frame; request a repaint after them.
//!
//! ```
//! use egui_theme_kit::tiling::{self, PaneAction, PaneHost, Side, TilesOptions, egui_tiles};
//!
//! struct Docs;
//!
//! impl PaneHost<u32> for Docs {
//!     fn pane_ui(&mut self, ui: &mut egui::Ui, _tile: egui_tiles::TileId, doc: &mut u32) -> PaneAction {
//!         ui.label(format!("Document {doc}"));
//!         PaneAction::None
//!     }
//!
//!     fn title(&mut self, doc: &u32) -> egui::WidgetText {
//!         format!("Document {doc}").into()
//!     }
//!
//!     fn scope(&mut self, _tile: egui_tiles::TileId, doc: &u32) -> Option<egui::Id> {
//!         Some(egui::Id::unique(("doc", *doc)))
//!     }
//! }
//!
//! /// A document dragged in from a list beside the tree.
//! struct DocDrag(u32);
//!
//! fn panes(ui: &mut egui::Ui, tree: &mut egui_tiles::Tree<u32>, focused: &mut Option<egui_tiles::TileId>) {
//!     let options = TilesOptions { focused: *focused, ..TilesOptions::default() };
//!     let response = tiling::show(ui, tree, &mut Docs, &options);
//!     if let Some(tile) = response.pressed {
//!         *focused = Some(tile);
//!     }
//!     let style = egui_theme_kit::tiles_style(ui.ctx());
//!     let drop = tiling::DropOptions::default();
//!     let full = tiling::pane_count(tree) >= 4;
//!     if let Some((doc, target)) =
//!         tiling::accept_drop::<DocDrag, _>(ui, tree, &style, &drop, |_, t| t.side == Side::Center || !full)
//!     {
//!         if let Ok(tile) = tiling::insert_beside(tree, target.tile, target.side, doc.0, 0.5) {
//!             *focused = Some(tile);
//!         }
//!         ui.ctx().request_repaint();
//!     }
//! }
//!
//! let mut tree = tiling::single(egui::Id::unique("docs"), 1);
//! let first = tree.root.expect("a lone pane is the root");
//! let second = tiling::insert_beside(&mut tree, first, Side::Right, 2, 0.5).unwrap();
//! assert_eq!(tiling::panes_in_order(&tree), vec![first, second]);
//! # let _ = panes;
//! ```

mod behavior;
mod drop;
mod edit;
mod style;
#[cfg(test)]
mod tests;

pub use egui_tiles;

pub use behavior::{KitBehavior, PaneAction, PaneHost, TilesOptions, TilesResponse, show};
pub use drop::{
    DropOptions, DropTarget, PaneDrag, Side, accept_drop, drop_target, paint_drop_preview,
    preview_rect, side_at,
};
pub use edit::{
    SPLIT, close_pane, insert_beside, move_beside, normalize_shares, open_side, pane_count,
    pane_mut, panes_in_order, single, visible_panes,
};
pub use style::TilesStyle;
