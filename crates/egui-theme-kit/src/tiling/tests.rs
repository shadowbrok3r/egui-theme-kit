//! Tree edits, drop targets, the drop round trip, pane actions, pane scopes and saved layouts.

use std::collections::HashSet;
use std::sync::Arc;

use egui::{
    CentralPanel, Color32, Context, Event, Id, LayerId, Modifiers, Order, PointerButton, Pos2,
    RawInput, Rect, Shape, Stroke, Ui, Vec2, WidgetText, epaint::RectShape, pos2, vec2,
};
use egui_tiles::{Behavior, Container, ContainerKind, LinearDir, Tile, TileId, Tree, UiResponse};

use super::*;
use crate::{
    metrics::{self, Density, Metrics},
    tokens::Tokens,
};

const SIZE: Vec2 = Vec2::new(800.0, 600.0);

#[derive(Default)]
struct Host {
    scopes: Vec<(TileId, Id)>,
    /// Count of frames each pane drew, kept in its scope's memory.
    visits: Vec<(TileId, u32)>,
    action: Option<(TileId, PaneAction)>,
    /// Scopes panes by their value instead of their tile.
    keyed: bool,
}

/// The scope a keyed host gives `pane`.
fn keyed_scope(pane: &str) -> Id {
    Id::unique(("egui_theme_kit.tiling.test", pane))
}

impl PaneHost<&'static str> for Host {
    fn pane_ui(&mut self, ui: &mut Ui, tile: TileId, pane: &mut &'static str) -> PaneAction {
        self.scopes.push((tile, ui.scope_id()));
        let id = ui.make_persistent_id("visits");
        let visits = ui.data_mut(|d| {
            let n = d.get_temp_mut_or_default::<u32>(id);
            *n += 1;
            *n
        });
        self.visits.push((tile, visits));
        ui.label(*pane);
        match self.action {
            Some((t, a)) if t == tile => a,
            _ => PaneAction::None,
        }
    }

    fn title(&mut self, pane: &&'static str) -> WidgetText {
        (*pane).into()
    }

    fn scope(&mut self, _tile: TileId, pane: &&'static str) -> Option<Id> {
        self.keyed.then(|| keyed_scope(pane))
    }
}

/// Shapes painted in one frame, in paint order.
struct Painted(Vec<Shape>);

impl Painted {
    /// Rect shapes, in paint order.
    fn rects(&self) -> impl Iterator<Item = &RectShape> {
        self.0.iter().filter_map(|shape| match shape {
            Shape::Rect(rect) => Some(rect),
            _ => None,
        })
    }

    /// Rects filled with `fill`.
    fn fills(&self, fill: Color32) -> Vec<Rect> {
        self.rects()
            .filter(|r| r.fill == fill)
            .map(|r| r.rect)
            .collect()
    }

    /// Whether `rect` was outlined with `stroke`.
    fn outlines(&self, rect: Rect, stroke: Stroke) -> bool {
        self.rects().any(|r| r.rect == rect && r.stroke == stroke)
    }

    /// Paint position of the first `rect` filled with `fill`.
    fn filled_at(&self, rect: Rect, fill: Color32) -> Option<usize> {
        self.0
            .iter()
            .position(|shape| matches!(shape, Shape::Rect(r) if r.rect == rect && r.fill == fill))
    }

    /// Paint position of the last text drawn inside `rect`.
    fn last_text_in(&self, rect: Rect) -> Option<usize> {
        self.0.iter().rposition(
            |shape| matches!(shape, Shape::Text(t) if rect.contains_rect(t.visual_bounding_rect())),
        )
    }
}

/// Appends `shape` to `out`, unpacking nested lists in paint order.
fn flatten(shape: Shape, out: &mut Vec<Shape>) {
    match shape {
        Shape::Vec(nested) => nested.into_iter().for_each(|shape| flatten(shape, out)),
        shape => out.push(shape),
    }
}

/// Runs one frame of `f` in a central panel and returns what it painted.
fn paint(ctx: &Context, events: Vec<Event>, mut f: impl FnMut(&mut Ui)) -> Painted {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        CentralPanel::default().show(ui, |ui| f(ui));
    });
    let mut shapes = Vec::new();
    for clipped in std::mem::take(&mut output.shapes) {
        flatten(clipped.shape, &mut shapes);
    }
    output.drop_without_applying_deltas();
    Painted(shapes)
}

fn frame(ctx: &Context, events: Vec<Event>, f: impl FnMut(&mut Ui)) {
    paint(ctx, events, f);
}

/// One frame of `tree` drawn through `host` with `options`; returns what it painted.
fn paint_tree(
    ctx: &Context,
    tree: &mut Tree<&'static str>,
    host: &mut Host,
    options: &TilesOptions,
    events: Vec<Event>,
) -> Painted {
    paint(ctx, events, |ui| {
        let _ = show(ui, tree, host, options);
    })
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn kind(tree: &Tree<&'static str>, tile: TileId) -> Option<ContainerKind> {
    tree.tiles.get(tile)?.kind()
}

fn children(tree: &Tree<&'static str>, tile: TileId) -> Vec<TileId> {
    tree.tiles
        .get_container(tile)
        .map(|c| c.children_vec())
        .unwrap_or_default()
}

fn share(tree: &Tree<&'static str>, parent: TileId, child: TileId) -> f32 {
    match tree.tiles.get(parent) {
        Some(Tile::Container(Container::Linear(l))) => l.shares[child],
        other => panic!("{parent:?} is not a linear container: {other:?}"),
    }
}

fn no_tabs(tree: &Tree<&'static str>) -> bool {
    tree.tiles
        .tiles()
        .all(|t| t.kind() != Some(ContainerKind::Tabs))
}

fn root(tree: &Tree<&'static str>) -> TileId {
    tree.root.expect("the tree has a root")
}

/// `a` and `b` side by side.
fn pair(id: &str) -> (Tree<&'static str>, TileId, TileId) {
    let mut tree = single(Id::unique(id), "a");
    let a = root(&tree);
    let b = insert_beside(&mut tree, a, Side::Right, "b", 0.5).expect("a is in the tree");
    (tree, a, b)
}

#[test]
fn splitting_a_lone_root_wraps_it_in_a_row() {
    let (tree, a, b) = pair("lone");
    let r = root(&tree);
    assert_eq!(kind(&tree, r), Some(ContainerKind::Horizontal));
    assert_eq!(children(&tree, r), vec![a, b]);
    assert_eq!(share(&tree, r, a), share(&tree, r, b));
}

#[test]
fn a_same_direction_split_halves_the_target_and_keeps_the_rest() {
    let (mut tree, a, b) = pair("same");
    let c = insert_beside(&mut tree, b, Side::Right, "c", 0.5).unwrap();
    let r = root(&tree);
    assert_eq!(children(&tree, r), vec![a, b, c]);
    let (sa, sb, sc) = (share(&tree, r, a), share(&tree, r, b), share(&tree, r, c));
    assert!(
        (sa - 2.0 * sb).abs() < 1e-4 && (sb - sc).abs() < 1e-4,
        "{sa} {sb} {sc}"
    );
    assert!((sa + sb + sc - 3.0).abs() < 1e-4);
    let d = insert_beside(&mut tree, a, Side::Left, "d", 0.5).unwrap();
    assert_eq!(children(&tree, r), vec![d, a, b, c]);
}

#[test]
fn a_cross_direction_split_wraps_the_target_in_its_place() {
    let (mut tree, a, b) = pair("cross");
    let r = root(&tree);
    let before = share(&tree, r, b);
    let c = insert_beside(&mut tree, b, Side::Bottom, "c", 0.5).unwrap();
    let w = tree.tiles.parent_of(b).unwrap();
    assert_ne!(w, r);
    assert_eq!(kind(&tree, w), Some(ContainerKind::Vertical));
    assert_eq!(children(&tree, w), vec![b, c]);
    assert_eq!(children(&tree, r), vec![a, w]);
    assert_eq!(share(&tree, r, w), before);
    assert!(no_tabs(&tree));
}

#[test]
fn the_centre_and_strangers_hand_the_pane_back() {
    let (mut tree, a, _) = pair("back");
    assert_eq!(
        insert_beside(&mut tree, a, Side::Center, "x", 0.5),
        Err("x")
    );
    let stranger = tree.tiles.insert_pane("y");
    assert_eq!(
        insert_beside(&mut tree, stranger, Side::Left, "x", 0.5),
        Err("x")
    );
}

#[test]
fn closing_returns_the_pane_and_collapses_what_it_leaves() {
    let (mut tree, a, b) = pair("close");
    let c = insert_beside(&mut tree, b, Side::Bottom, "c", 0.5).unwrap();
    assert_eq!(close_pane(&mut tree, c, &SPLIT), Some("c"));
    let r = root(&tree);
    assert_eq!(children(&tree, r), vec![a, b]);
    assert_eq!(close_pane(&mut tree, b, &SPLIT), Some("b"));
    assert_eq!(tree.root, Some(a));
    assert_eq!(close_pane(&mut tree, a, &SPLIT), Some("a"));
    assert_eq!(tree.root, None);
    assert!(tree.is_empty());
}

#[test]
fn closing_hands_the_space_to_the_neighbour() {
    let (mut tree, a, b) = pair("heir");
    let c = insert_beside(&mut tree, b, Side::Right, "c", 0.5).unwrap();
    let r = root(&tree);
    let (sa, sb, sc) = (share(&tree, r, a), share(&tree, r, b), share(&tree, r, c));
    close_pane(&mut tree, c, &SPLIT);
    assert!((share(&tree, r, b) - (sb + sc)).abs() < 1e-4);
    assert!((share(&tree, r, a) - sa).abs() < 1e-4);
}

#[test]
fn moving_a_pane_rearranges_without_tabs() {
    let (mut tree, a, b) = pair("move");
    let c = insert_beside(&mut tree, b, Side::Right, "c", 0.5).unwrap();
    assert!(!move_beside(&mut tree, a, a, Side::Left, 0.5, &SPLIT));
    assert!(!move_beside(&mut tree, a, c, Side::Center, 0.5, &SPLIT));
    assert!(move_beside(&mut tree, a, c, Side::Bottom, 0.5, &SPLIT));
    let w = tree.tiles.parent_of(a).unwrap();
    assert_eq!(kind(&tree, w), Some(ContainerKind::Vertical));
    assert_eq!(children(&tree, w), vec![c, a]);
    assert_eq!(children(&tree, root(&tree)), vec![b, w]);
    assert!(move_beside(&mut tree, a, b, Side::Left, 0.5, &SPLIT));
    assert_eq!(children(&tree, root(&tree)), vec![a, b, c]);
    assert!(no_tabs(&tree));
}

#[test]
fn side_at_picks_the_nearest_edge_or_the_centre() {
    let r = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0));
    let edges = DropOptions::default();
    assert_eq!(side_at(r, pos2(10.0, 100.0), &edges), Side::Left);
    assert_eq!(side_at(r, pos2(390.0, 100.0), &edges), Side::Right);
    assert_eq!(side_at(r, pos2(200.0, 5.0), &edges), Side::Top);
    assert_eq!(side_at(r, pos2(200.0, 195.0), &edges), Side::Bottom);
    assert_ne!(side_at(r, pos2(200.0, 100.0), &edges), Side::Center);
    let centre = DropOptions {
        center: true,
        ..edges
    };
    assert_eq!(side_at(r, pos2(200.0, 100.0), &centre), Side::Center);
    assert_eq!(side_at(r, pos2(20.0, 100.0), &centre), Side::Left);
}

#[test]
fn drop_targets_come_from_the_laid_out_panes() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("target");
    let mut host = Host::default();
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &TilesOptions::default());
    });
    let (ra, rb) = (tree.tiles.rect(a).unwrap(), tree.tiles.rect(b).unwrap());
    assert!(
        ra.right() < rb.left(),
        "the gap separates {ra:?} and {rb:?}"
    );
    let gap = rb.left() - ra.right();
    let edges = DropOptions::default();
    let t = drop_target(&tree, pos2(rb.left() + 5.0, rb.center().y), gap, &edges).unwrap();
    assert_eq!((t.tile, t.side), (b, Side::Left));
    assert_eq!(t.preview, preview_rect(rb, Side::Left));
    let in_gap = pos2(rb.left() - 1.0, rb.center().y);
    assert_eq!(
        drop_target(&tree, in_gap, gap, &edges).map(|t| t.tile),
        Some(b)
    );
    let tall = DropOptions {
        min_half: 250.0,
        ..edges
    };
    assert!(
        rb.width() * 0.5 < 250.0 && rb.height() * 0.5 >= 250.0,
        "{rb:?}"
    );
    let t = drop_target(&tree, pos2(rb.left() + 5.0, rb.bottom() - 60.0), gap, &tall).unwrap();
    assert_eq!(t.side, Side::Bottom);
    assert_eq!(
        visible_panes(&tree).iter().map(|p| p.0).collect::<Vec<_>>(),
        vec![a, b]
    );
}

#[derive(Debug, PartialEq)]
struct Doc(u32);

#[test]
fn a_payload_released_on_a_pane_edge_is_returned_with_its_target() {
    let ctx = Context::default();
    let (mut tree, _, b) = pair("drop");
    let mut host = Host::default();
    let options = TilesOptions::default();
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    let rb = tree.tiles.rect(b).unwrap();
    let pos = pos2(rb.right() - 5.0, rb.center().y);
    let mut got = None;
    frame(
        &ctx,
        vec![Event::PointerMoved(pos), press(pos, true)],
        |ui| {
            egui::DragAndDrop::set_payload(ui.ctx(), Doc(7));
            let style = TilesStyle::from_ctx(ui.ctx());
            let _ = show(ui, &mut tree, &mut host, &options);
            got = accept_drop::<Doc, _>(ui, &tree, &style, &DropOptions::default(), |_, _| true);
        },
    );
    assert!(got.is_none(), "nothing lands before the release");
    frame(&ctx, vec![press(pos, false)], |ui| {
        let style = TilesStyle::from_ctx(ui.ctx());
        let _ = show(ui, &mut tree, &mut host, &options);
        got = accept_drop::<Doc, _>(ui, &tree, &style, &DropOptions::default(), |_, _| true);
    });
    let (doc, target) = got.expect("the release returns the payload");
    assert_eq!(*doc, Doc(7));
    assert_eq!((target.tile, target.side), (b, Side::Right));
    assert!(!egui::DragAndDrop::has_any_payload(&ctx));
    let c = insert_beside(&mut tree, target.tile, target.side, "c", 0.5).unwrap();
    assert_eq!(children(&tree, root(&tree))[2], c);
}

#[test]
fn a_close_action_removes_the_pane_after_the_frame() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("action");
    let mut host = Host {
        action: Some((b, PaneAction::Close)),
        ..Host::default()
    };
    let mut response = None;
    frame(&ctx, vec![], |ui| {
        response = Some(show(ui, &mut tree, &mut host, &TilesOptions::default()));
    });
    let response = response.unwrap();
    assert_eq!(response.closed, vec![(b, "b")]);
    assert_eq!(tree.root, Some(a));
}

#[test]
fn a_press_reports_its_pane() {
    let ctx = Context::default();
    let (mut tree, a, _) = pair("press");
    let mut host = Host::default();
    let options = TilesOptions::default();
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    let at = tree.tiles.rect(a).unwrap().center();
    let mut pressed = None;
    frame(&ctx, vec![Event::PointerMoved(at), press(at, true)], |ui| {
        pressed = show(ui, &mut tree, &mut host, &options).pressed;
    });
    assert_eq!(pressed, Some(a));
}

#[test]
fn a_pane_drag_moves_the_pane_where_it_is_released() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("pane_drag");
    let mut host = Host::default();
    let options = TilesOptions {
        move_panes: true,
        ..TilesOptions::default()
    };
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    let start = tree.tiles.rect(a).unwrap().center();
    host.action = Some((a, PaneAction::DragStarted));
    frame(
        &ctx,
        vec![Event::PointerMoved(start), press(start, true)],
        |ui| {
            let _ = show(ui, &mut tree, &mut host, &options);
        },
    );
    host.action = None;
    let rb = tree.tiles.rect(b).unwrap();
    let end = pos2(rb.center().x, rb.bottom() - 5.0);
    frame(&ctx, vec![Event::PointerMoved(end)], |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    let mut moved = None;
    frame(&ctx, vec![press(end, false)], |ui| {
        moved = show(ui, &mut tree, &mut host, &options).moved;
    });
    let (tile, target) = moved.expect("the release moves the pane");
    assert_eq!((tile, target.tile, target.side), (a, b, Side::Bottom));
    assert_eq!(kind(&tree, root(&tree)), Some(ContainerKind::Vertical));
    assert_eq!(children(&tree, root(&tree)), vec![b, a]);
}

/// Records the scope egui_tiles gives each pane.
struct Raw(Vec<(TileId, Id)>);

impl Behavior<&'static str> for Raw {
    fn pane_ui(&mut self, ui: &mut Ui, tile: TileId, _pane: &mut &'static str) -> UiResponse {
        self.0.push((tile, ui.scope_id()));
        UiResponse::None
    }

    fn tab_title_for_pane(&mut self, pane: &&'static str) -> WidgetText {
        (*pane).into()
    }
}

#[test]
fn kit_pane_scopes_survive_a_wrap_that_moves_the_tile_scope() {
    let ctx = Context::default();
    let (mut tree, _, b) = pair("scope");
    let scope_of = |v: &[(TileId, Id)]| v.iter().find(|(t, _)| *t == b).map(|(_, s)| *s);

    let mut raw = Raw(Vec::new());
    let mut host = Host::default();
    frame(&ctx, vec![], |ui| tree.ui(&mut raw, ui));
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &TilesOptions::default());
    });
    let (raw_before, kit_before) = (scope_of(&raw.0), scope_of(&host.scopes));

    insert_beside(&mut tree, b, Side::Bottom, "c", 0.5).unwrap();
    raw.0.clear();
    host.scopes.clear();
    frame(&ctx, vec![], |ui| tree.ui(&mut raw, ui));
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &TilesOptions::default());
    });
    assert_ne!(
        scope_of(&raw.0),
        raw_before,
        "egui_tiles rescopes a re-parented pane"
    );
    assert_eq!(
        scope_of(&host.scopes),
        kit_before,
        "the kit scope stays put"
    );
}

#[test]
fn the_style_follows_the_tokens_and_the_density() {
    for density in Density::ALL {
        let ctx = Context::default();
        metrics::set_density(&ctx, density);
        metrics::install_overlaid_style(&ctx, egui::Style::default());
        let s = TilesStyle::from_ctx(&ctx);
        let (t, m) = (Tokens::get(&ctx), Metrics::for_density(density));
        assert_eq!(s.tab_bar_h - 8.0, m.control_h, "{density:?}");
        assert_eq!(s.drop_fill, t.primary.gamma_multiply(0.22));
        assert_eq!(s.divider_dragged.color, t.primary);
        assert_eq!(TilesStyle::cards(&ctx).pane_fill, t.raised);
    }
}

#[test]
fn a_tree_of_strings_round_trips_through_json() {
    let mut tree = single(Id::unique("json"), "a".to_owned());
    let a = tree.root.unwrap();
    insert_beside(&mut tree, a, Side::Bottom, "b".to_owned(), 0.3).unwrap();
    let json = serde_json::to_string(&tree).unwrap();
    let back: Tree<String> = serde_json::from_str(&json).unwrap();
    assert_eq!(tree, back);
}

/// Rect of `tile` after one frame of `tree`.
fn laid_out(ctx: &Context, tree: &mut Tree<&'static str>, tile: TileId) -> Rect {
    let mut host = Host::default();
    frame(ctx, vec![], |ui| {
        let _ = show(ui, tree, &mut host, &TilesOptions::default());
    });
    tree.tiles.rect(tile).expect("the tile is laid out")
}

/// What `accept_drop` returned on the press frame and on the release frame of a `Doc` dragged in and released at `pos`.
type DocDrop = (
    Option<(Arc<Doc>, DropTarget)>,
    Option<(Arc<Doc>, DropTarget)>,
);

/// Presses at `pos` with a `Doc` in flight, then releases there.
fn drop_doc(
    ctx: &Context,
    tree: &mut Tree<&'static str>,
    pos: Pos2,
    options: &DropOptions,
    accepts: &dyn Fn(&Doc, &DropTarget) -> bool,
) -> DocDrop {
    let mut host = Host::default();
    let tiles = TilesOptions::default();
    let mut pressed = None;
    frame(
        ctx,
        vec![Event::PointerMoved(pos), press(pos, true)],
        |ui| {
            egui::DragAndDrop::set_payload(ui.ctx(), Doc(1));
            let style = TilesStyle::from_ctx(ui.ctx());
            let _ = show(ui, tree, &mut host, &tiles);
            pressed = accept_drop::<Doc, _>(ui, tree, &style, options, accepts);
        },
    );
    let mut released = None;
    frame(ctx, vec![press(pos, false)], |ui| {
        let style = TilesStyle::from_ctx(ui.ctx());
        let _ = show(ui, tree, &mut host, &tiles);
        released = accept_drop::<Doc, _>(ui, tree, &style, options, accepts);
    });
    (pressed, released)
}

#[test]
fn a_drop_on_each_edge_splits_the_pane_on_that_side() {
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        let ctx = Context::default();
        let mut tree = single(Id::unique(("edge", side)), "a");
        let a = root(&tree);
        let r = laid_out(&ctx, &mut tree, a);
        let pos = match side {
            Side::Left => pos2(r.left() + 5.0, r.center().y),
            Side::Right => pos2(r.right() - 5.0, r.center().y),
            Side::Top => pos2(r.center().x, r.top() + 5.0),
            _ => pos2(r.center().x, r.bottom() - 5.0),
        };
        let (early, got) = drop_doc(&ctx, &mut tree, pos, &DropOptions::default(), &|_, _| true);
        assert!(
            early.is_none(),
            "{side:?}: nothing lands before the release"
        );
        let (_, target) = got.unwrap_or_else(|| panic!("{side:?}: the release lands"));
        assert_eq!((target.tile, target.side), (a, side));
        assert_eq!((target.pane, target.preview), (r, preview_rect(r, side)));
        assert!(
            !egui::DragAndDrop::has_any_payload(&ctx),
            "{side:?}: the drop took the payload"
        );

        let x = insert_beside(&mut tree, a, target.side, "x", 0.5).unwrap();
        let row = root(&tree);
        let want = match side.dir() {
            Some(LinearDir::Horizontal) => ContainerKind::Horizontal,
            _ => ContainerKind::Vertical,
        };
        assert_eq!(kind(&tree, row), Some(want), "{side:?}");
        let order = if side.before() {
            vec![x, a]
        } else {
            vec![a, x]
        };
        assert_eq!(children(&tree, row), order, "{side:?}");
        let new = laid_out(&ctx, &mut tree, x);
        let preview = preview_rect(r, side);
        assert!(
            (new.center() - preview.center()).length() < 6.0,
            "{side:?}: the new pane lands where the preview showed, {new:?} vs {preview:?}"
        );
    }
}

#[test]
fn a_drop_on_the_centre_hands_the_pane_back_to_replace_the_target() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("centre");
    let rb = laid_out(&ctx, &mut tree, b);
    let centre = DropOptions {
        center: true,
        ..DropOptions::default()
    };
    let (early, got) = drop_doc(&ctx, &mut tree, rb.center(), &centre, &|_, _| true);
    assert!(early.is_none());
    let (doc, target) = got.expect("the centre takes the drop");
    assert_eq!(*doc, Doc(1));
    assert_eq!(
        (target.tile, target.side, target.preview),
        (b, Side::Center, rb)
    );
    assert_eq!(
        insert_beside(&mut tree, target.tile, target.side, "x", 0.5),
        Err("x")
    );
    *pane_mut(&mut tree, target.tile).expect("b is a pane") = "x";
    assert_eq!(tree.tiles.get_pane(&b), Some(&"x"));
    assert_eq!(children(&tree, root(&tree)), vec![a, b]);

    let off_centre = rb.center() + vec2(rb.width() * 0.2, 0.0);
    let (_, edge) = drop_doc(
        &ctx,
        &mut tree,
        off_centre,
        &DropOptions::default(),
        &|_, _| true,
    );
    assert_eq!(
        edge.map(|(_, t)| t.side),
        Some(Side::Right),
        "without centre drops the middle goes to the nearest edge"
    );
}

#[test]
fn a_full_tree_refuses_splits_but_takes_centre_drops() {
    const MAX: usize = 2;
    let ctx = Context::default();
    let (mut tree, _, b) = pair("full");
    let rb = laid_out(&ctx, &mut tree, b);
    let count = pane_count(&tree);
    assert_eq!(count, MAX);
    let guard = move |_: &Doc, t: &DropTarget| t.side == Side::Center || count < MAX;
    let centre = DropOptions {
        center: true,
        ..DropOptions::default()
    };
    let edge = pos2(rb.right() - 5.0, rb.center().y);
    let (_, refused) = drop_doc(&ctx, &mut tree, edge, &centre, &guard);
    assert!(refused.is_none(), "a full tree takes no split");
    assert!(
        !egui::DragAndDrop::has_any_payload(&ctx),
        "the release still ends the drag"
    );
    let (_, taken) = drop_doc(&ctx, &mut tree, rb.center(), &centre, &guard);
    assert_eq!(
        taken.map(|(_, t)| (t.tile, t.side)),
        Some((b, Side::Center))
    );
    assert_eq!(pane_count(&tree), MAX);
}

/// A layer drawn above the tree.
#[derive(Clone, Copy, Debug)]
enum Cover {
    Area,
    Window,
    Popup,
}

impl Cover {
    /// Draws the cover over a square around `at`.
    fn show(self, ctx: &Context, at: Pos2) {
        let corner = at - vec2(40.0, 40.0);
        let body = |ui: &mut Ui| {
            ui.allocate_space(vec2(120.0, 120.0));
        };
        match self {
            Self::Area => {
                egui::Area::new(Id::unique("cover_area"))
                    .order(Order::Foreground)
                    .fixed_pos(corner)
                    .show(ctx, body);
            }
            Self::Window => {
                egui::Window::new("Cover").fixed_pos(corner).show(ctx, body);
            }
            Self::Popup => {
                egui::Popup::new(
                    Id::unique("cover_popup"),
                    ctx.clone(),
                    corner,
                    LayerId::background(),
                )
                .open(true)
                .show(body);
            }
        }
    }
}

/// What a `Doc` pressed and released at one point did.
struct Released {
    /// Drop previews painted on the press and release frames.
    previews: Vec<Rect>,
    /// What `accept_drop` handed back on the release frame.
    got: Option<(Arc<Doc>, DropTarget)>,
    /// Whether the payload was still in flight after the release frame's `accept_drop`.
    left: bool,
}

/// Presses and releases a `Doc` at `pos`, drawing `cover` before the tree in both frames.
fn release_doc(
    ctx: &Context,
    tree: &mut Tree<&'static str>,
    pos: Pos2,
    cover: Option<Cover>,
) -> Released {
    let mut host = Host::default();
    let options = TilesOptions::default();
    let style = TilesStyle::from_ctx(ctx);
    let (mut got, mut left, mut previews) = (None, false, Vec::new());
    for (events, start) in [
        (vec![Event::PointerMoved(pos), press(pos, true)], true),
        (vec![press(pos, false)], false),
    ] {
        let painted = paint(ctx, events, |ui| {
            if start {
                egui::DragAndDrop::set_payload(ui.ctx(), Doc(1));
            }
            if let Some(cover) = cover {
                cover.show(ui.ctx(), pos);
            }
            let _ = show(ui, tree, &mut host, &options);
            got = accept_drop::<Doc, _>(ui, tree, &style, &DropOptions::default(), |_, _| true);
            left = egui::DragAndDrop::has_any_payload(ui.ctx());
        });
        previews.extend(painted.fills(style.drop_fill));
    }
    Released {
        previews,
        got,
        left,
    }
}

#[test]
fn drops_over_a_popup_area_or_window_above_the_tree_are_left_alone() {
    for cover in [Cover::Area, Cover::Window, Cover::Popup] {
        let ctx = Context::default();
        let (mut tree, _, b) = pair("covered");
        let rb = laid_out(&ctx, &mut tree, b);
        let pos = pos2(rb.left() + 30.0, rb.center().y);
        let preview = preview_rect(rb, Side::Left);

        let open = release_doc(&ctx, &mut tree, pos, None);
        assert_eq!(
            open.previews,
            vec![preview, preview],
            "{cover:?}: an open pane previews the drop"
        );
        assert_eq!(
            open.got.map(|(_, t)| (t.tile, t.side)),
            Some((b, Side::Left)),
            "{cover:?}: an open pane takes the drop"
        );

        let mut host = Host::default();
        for _ in 0..2 {
            frame(&ctx, vec![], |ui| {
                cover.show(ui.ctx(), pos);
                let _ = show(ui, &mut tree, &mut host, &TilesOptions::default());
            });
        }
        let covered = release_doc(&ctx, &mut tree, pos, Some(cover));
        assert!(
            covered.previews.is_empty(),
            "{cover:?}: previews under the cover {:?}",
            covered.previews
        );
        assert!(
            covered.got.is_none(),
            "{cover:?}: no drop lands under the cover"
        );
        assert!(covered.left, "{cover:?}: the payload stays for the cover");
    }
}

#[test]
fn pane_count_counts_the_panes_reachable_from_the_root() {
    let (mut tree, a, b) = pair("count");
    assert_eq!(pane_count(&tree), 2);
    let _stranger = tree.tiles.insert_pane("y");
    assert_eq!(pane_count(&tree), 2, "a detached pane does not count");
    insert_beside(&mut tree, b, Side::Bottom, "c", 0.5).unwrap();
    assert_eq!(pane_count(&tree), 3);
    let first = tree.tiles.insert_pane("t1");
    let second = tree.tiles.insert_pane("t2");
    let tabs = tree.tiles.insert_tab_tile(vec![first, second]);
    let r = root(&tree);
    if let Some(Tile::Container(row)) = tree.tiles.get_mut(r) {
        row.add_child(tabs);
        row.add_child(r);
    }
    assert_eq!(
        pane_count(&tree),
        5,
        "hidden tabs count and a cycle ends the walk"
    );
    close_pane(&mut tree, a, &SPLIT);
    assert_eq!(pane_count(&tree), 4);
    assert_eq!(
        pane_count(&Tree::<&str>::empty(Id::unique("count_empty"))),
        0
    );
}

#[test]
fn closing_the_last_pane_empties_the_tree_and_the_empty_tree_still_draws() {
    let ctx = Context::default();
    let mut tree = single(Id::unique("last"), "a");
    let a = root(&tree);
    let mut host = Host {
        action: Some((a, PaneAction::Close)),
        ..Host::default()
    };
    let options = TilesOptions::default();
    let mut response = None;
    frame(&ctx, vec![], |ui| {
        response = Some(show(ui, &mut tree, &mut host, &options));
    });
    assert_eq!(response.take().unwrap().closed, vec![(a, "a")]);
    assert!(tree.is_empty());
    assert_eq!(pane_count(&tree), 0);

    host.action = None;
    let at = pos2(100.0, 100.0);
    frame(&ctx, vec![Event::PointerMoved(at), press(at, true)], |ui| {
        response = Some(show(ui, &mut tree, &mut host, &options));
    });
    let response = response.unwrap();
    assert!(response.closed.is_empty() && response.moved.is_none());
    assert_eq!(response.pressed, None);
    assert!(visible_panes(&tree).is_empty());
    assert_eq!(
        insert_beside(&mut tree, a, Side::Right, "b", 0.5),
        Err("b"),
        "an empty tree has no target"
    );
}

#[test]
fn close_pane_leaves_containers_and_closed_tiles_alone() {
    let (mut tree, a, b) = pair("close_root");
    let r = root(&tree);
    assert_eq!(
        close_pane(&mut tree, r, &SPLIT),
        None,
        "the root row is no pane"
    );
    assert_eq!(children(&tree, r), vec![a, b]);
    assert_eq!(close_pane(&mut tree, a, &SPLIT), Some("a"));
    assert_eq!(
        close_pane(&mut tree, a, &SPLIT),
        None,
        "a closed pane is gone"
    );
    assert_eq!(tree.root, Some(b));
    assert_eq!(close_pane(&mut tree, b, &SPLIT), Some("b"));
    assert!(tree.is_empty());
}

/// The scope of `tile` in the last frame `host` drew.
fn scope_in(host: &Host, tile: TileId) -> Option<Id> {
    host.scopes
        .iter()
        .find(|(t, _)| *t == tile)
        .map(|(_, s)| *s)
}

#[test]
fn host_scopes_keep_pane_state_through_a_split_and_a_close() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("keyed");
    let mut host = Host {
        keyed: true,
        ..Host::default()
    };
    let draw = |tree: &mut Tree<&'static str>, host: &mut Host| {
        host.scopes.clear();
        frame(&ctx, vec![], |ui| {
            let _ = show(ui, tree, host, &TilesOptions::default());
        });
    };
    draw(&mut tree, &mut host);
    assert_eq!(scope_in(&host, a), Some(keyed_scope("a")));
    assert_eq!(scope_in(&host, b), Some(keyed_scope("b")));

    let c = insert_beside(&mut tree, b, Side::Bottom, "c", 0.5).unwrap();
    draw(&mut tree, &mut host);
    assert_eq!(
        scope_in(&host, b),
        Some(keyed_scope("b")),
        "after the split"
    );
    assert_eq!(scope_in(&host, c), Some(keyed_scope("c")));
    let scopes: HashSet<Id> = host.scopes.iter().map(|(_, s)| *s).collect();
    assert_eq!(scopes.len(), 3, "every pane has a scope of its own");

    close_pane(&mut tree, a, &SPLIT);
    assert_eq!(kind(&tree, root(&tree)), Some(ContainerKind::Vertical));
    draw(&mut tree, &mut host);
    assert_eq!(
        scope_in(&host, b),
        Some(keyed_scope("b")),
        "after the close"
    );
    let visits = host.visits.iter().filter(|(t, _)| *t == b).map(|(_, n)| *n);
    assert_eq!(
        visits.collect::<Vec<_>>(),
        vec![1, 2, 3],
        "b's widget state lives on"
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Key(u32);

/// Draws keys and drops `stale` ones.
#[derive(Default)]
struct KeyHost {
    stale: Option<Key>,
}

impl PaneHost<Key> for KeyHost {
    fn pane_ui(&mut self, ui: &mut Ui, _tile: TileId, pane: &mut Key) -> PaneAction {
        ui.label(pane.0.to_string());
        PaneAction::None
    }

    fn title(&mut self, pane: &Key) -> WidgetText {
        pane.0.to_string().into()
    }

    fn retain(&mut self, pane: &Key) -> bool {
        self.stale != Some(*pane)
    }
}

#[test]
fn a_saved_layout_restores_its_panes_and_drops_stale_ones() {
    let ctx = Context::default();
    let mut tree = single(Id::unique("saved"), Key(1));
    let one = tree.root.unwrap();
    let two = insert_beside(&mut tree, one, Side::Right, Key(2), 0.4).unwrap();
    let three = insert_beside(&mut tree, two, Side::Bottom, Key(3), 0.3).unwrap();
    let json = serde_json::to_string(&tree).unwrap();
    let mut back: Tree<Key> = serde_json::from_str(&json).unwrap();
    assert_eq!(tree, back);

    let mut host = KeyHost::default();
    let options = TilesOptions::default();
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    let before = visible_panes(&tree);
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut back, &mut host, &options);
    });
    assert_eq!(
        visible_panes(&back),
        before,
        "the same panes in the same rects"
    );

    let four = insert_beside(&mut back, three, Side::Right, Key(4), 0.5).unwrap();
    assert!(
        ![one, two, three].contains(&four),
        "a restored tree hands out fresh ids"
    );
    host.stale = Some(Key(2));
    frame(&ctx, vec![], |ui| {
        let _ = show(ui, &mut back, &mut host, &options);
    });
    let keys: Vec<Key> = visible_panes(&back)
        .iter()
        .filter_map(|(t, _)| back.tiles.get_pane(t).copied())
        .collect();
    assert_eq!(keys, vec![Key(1), Key(3), Key(4)]);
    assert_eq!(pane_count(&back), 3);
}

/// Whether a press on `tile` with `options` leaves a kit pane drag in flight.
fn drags(
    ctx: &Context,
    tree: &mut Tree<&'static str>,
    tile: TileId,
    options: &TilesOptions,
) -> Option<PaneDrag> {
    let start = laid_out(ctx, tree, tile).center();
    let mut host = Host {
        action: Some((tile, PaneAction::DragStarted)),
        ..Host::default()
    };
    frame(
        ctx,
        vec![Event::PointerMoved(start), press(start, true)],
        |ui| {
            let _ = show(ui, tree, &mut host, options);
        },
    );
    egui::DragAndDrop::payload::<PaneDrag>(ctx).map(|d| *d)
}

#[test]
fn a_pane_drag_starts_only_with_several_panes_and_move_panes_on() {
    let defaults = TilesOptions::default();
    assert!(defaults.move_panes && !defaults.tile_drags);

    let mut lone = single(Id::unique("lone_drag"), "a");
    let a = root(&lone);
    assert_eq!(drags(&Context::default(), &mut lone, a, &defaults), None);

    let (mut tree, a, _) = pair("drag_off");
    let off = TilesOptions {
        move_panes: false,
        ..defaults
    };
    assert_eq!(drags(&Context::default(), &mut tree, a, &off), None);

    let (mut tree, a, _) = pair("drag_on");
    let id = tree.id();
    assert_eq!(
        drags(&Context::default(), &mut tree, a, &defaults),
        Some(PaneDrag { tree: id, tile: a })
    );
}

#[test]
fn a_pane_released_on_itself_stays_put() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("stay");
    let mut host = Host::default();
    let options = TilesOptions::default();
    let start = laid_out(&ctx, &mut tree, a).center();
    host.action = Some((a, PaneAction::DragStarted));
    frame(
        &ctx,
        vec![Event::PointerMoved(start), press(start, true)],
        |ui| {
            let _ = show(ui, &mut tree, &mut host, &options);
        },
    );
    host.action = None;
    let edge = start + vec2(-60.0, 0.0);
    let mut moved = None;
    for events in [vec![Event::PointerMoved(edge)], vec![press(edge, false)]] {
        frame(&ctx, events, |ui| {
            moved = moved.or(show(ui, &mut tree, &mut host, &options).moved);
        });
    }
    assert_eq!(moved, None);
    assert_eq!(children(&tree, root(&tree)), vec![a, b]);
    assert!(!egui::DragAndDrop::has_any_payload(&ctx));
}

/// One frame of `tree` with `tile` focused and asking to drag under card chrome; returns the paint and the pane drag in flight.
fn focused_drag(
    ctx: &Context,
    tree: &mut Tree<&'static str>,
    tile: TileId,
) -> (Painted, Option<PaneDrag>) {
    let mut host = Host {
        action: Some((tile, PaneAction::DragStarted)),
        ..Host::default()
    };
    let options = TilesOptions {
        style: Some(TilesStyle::cards(ctx)),
        focused: Some(tile),
        ..TilesOptions::default()
    };
    let painted = paint_tree(ctx, tree, &mut host, &options, vec![]);
    (
        painted,
        egui::DragAndDrop::payload::<PaneDrag>(ctx).map(|d| *d),
    )
}

#[test]
fn a_detached_pane_gives_a_lone_root_no_chrome_and_no_drag() {
    let ctx = Context::default();
    let style = TilesStyle::cards(&ctx);
    let (mut tree, a, b) = pair("chrome");
    let ra = laid_out(&ctx, &mut tree, a);
    let rb = tree.tiles.rect(b).unwrap();
    let (painted, drag) = focused_drag(&ctx, &mut tree, a);
    let fills = painted.fills(style.pane_fill);
    assert!(
        fills.contains(&ra) && fills.contains(&rb),
        "two panes get fills: {fills:?}"
    );
    assert!(
        painted.outlines(ra, style.focus),
        "the focused pane is outlined"
    );
    assert_eq!(
        drag,
        Some(PaneDrag {
            tree: tree.id(),
            tile: a
        })
    );

    let ctx = Context::default();
    let mut lone = single(Id::unique("lone_chrome"), "a");
    let a = root(&lone);
    let ra = laid_out(&ctx, &mut lone, a);
    let _detached = lone.tiles.insert_pane("y");
    assert_eq!((lone.tiles.len(), pane_count(&lone)), (2, 1));
    let (painted, drag) = focused_drag(&ctx, &mut lone, a);
    assert!(
        !painted.fills(style.pane_fill).contains(&ra),
        "a lone root gets no fill"
    );
    assert!(
        !painted.outlines(ra, style.focus),
        "a lone root gets no focus outline"
    );
    assert_eq!(drag, None, "a lone root starts no pane drag");
}

#[test]
fn a_kit_pane_drag_covers_the_dragged_pane_until_it_ends() {
    for cards in [false, true] {
        let ctx = Context::default();
        let (name, style) = if cards {
            ("cards", TilesStyle::cards(&ctx))
        } else {
            ("flat", TilesStyle::from_ctx(&ctx))
        };
        let options = TilesOptions {
            style: Some(style),
            ..TilesOptions::default()
        };
        let (mut tree, a, b) = pair("dragged_cover");
        let mut host = Host::default();
        let ra = laid_out(&ctx, &mut tree, a);
        let over = tree.tiles.rect(b).unwrap().center();
        let start = ra.center();
        host.action = Some((a, PaneAction::DragStarted));
        let events = vec![Event::PointerMoved(start), press(start, true)];
        paint_tree(&ctx, &mut tree, &mut host, &options, events);
        host.action = None;
        let events = vec![Event::PointerMoved(over)];
        let dragging = paint_tree(&ctx, &mut tree, &mut host, &options, events);
        assert_eq!(
            dragging.fills(style.dragged_cover),
            vec![ra],
            "{name}: the dragged pane is covered"
        );
        let cover = dragging.filled_at(ra, style.dragged_cover).unwrap();
        let label = dragging
            .last_text_in(ra)
            .expect("the dragged pane draws its label");
        assert!(
            label < cover,
            "{name}: the cover lies over the pane's label: label {label}, cover {cover}"
        );
        if cards {
            let card = dragging
                .filled_at(ra, style.pane_fill)
                .expect("the dragged pane is a card");
            assert!(
                card < cover,
                "{name}: the cover lies over the card: card {card}, cover {cover}"
            );
        }
        let events = vec![press(over, false)];
        paint_tree(&ctx, &mut tree, &mut host, &options, events);
        let after = paint_tree(&ctx, &mut tree, &mut host, &options, vec![]);
        assert!(
            after.fills(style.dragged_cover).is_empty(),
            "{name}: the cover ends with the drag"
        );
    }
}

#[test]
fn a_pane_drag_previews_no_drop_on_itself_or_on_a_centre() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("self_preview");
    let mut host = Host::default();
    let options = TilesOptions {
        drop: DropOptions {
            center: true,
            ..DropOptions::default()
        },
        ..TilesOptions::default()
    };
    let style = TilesStyle::from_ctx(&ctx);
    let ra = laid_out(&ctx, &mut tree, a);
    let rb = tree.tiles.rect(b).unwrap();
    let own_edge = pos2(ra.left() + 5.0, ra.center().y);
    let edge = pos2(rb.right() - 5.0, rb.center().y);
    for (pos, want) in [
        (own_edge, (a, Side::Left)),
        (edge, (b, Side::Right)),
        (rb.center(), (b, Side::Center)),
    ] {
        let target = drop_target(&tree, pos, style.gap, &options.drop);
        assert_eq!(target.map(|t| (t.tile, t.side)), Some(want));
    }
    let start = ra.center();
    host.action = Some((a, PaneAction::DragStarted));
    let events = vec![Event::PointerMoved(start), press(start, true)];
    paint_tree(&ctx, &mut tree, &mut host, &options, events);
    host.action = None;
    let mut previews_at = |pos: Pos2| {
        let events = vec![Event::PointerMoved(pos)];
        paint_tree(&ctx, &mut tree, &mut host, &options, events).fills(style.drop_fill)
    };
    assert!(
        previews_at(own_edge).is_empty(),
        "no preview over the dragged pane"
    );
    assert_eq!(
        previews_at(edge),
        vec![preview_rect(rb, Side::Right)],
        "another pane's edge previews the move"
    );
    assert!(
        previews_at(rb.center()).is_empty(),
        "no preview over a centre"
    );
    let mut moved = None;
    frame(&ctx, vec![press(rb.center(), false)], |ui| {
        moved = show(ui, &mut tree, &mut host, &options).moved;
    });
    assert_eq!(moved, None, "a centre release moves nothing");
    assert_eq!(children(&tree, root(&tree)), vec![a, b]);
}

#[test]
fn dragging_a_divider_resizes_the_panes_and_reports_an_edit() {
    let ctx = Context::default();
    let (mut tree, a, b) = pair("divider");
    let mut host = Host::default();
    let options = TilesOptions::default();
    let ra = laid_out(&ctx, &mut tree, a);
    let rb = tree.tiles.rect(b).unwrap();
    let grip = pos2((ra.right() + rb.left()) * 0.5, ra.center().y);
    let to = grip + vec2(80.0, 0.0);
    let mut edited = false;
    for events in [
        vec![Event::PointerMoved(grip), press(grip, true)],
        vec![Event::PointerMoved(grip + vec2(40.0, 0.0))],
        vec![Event::PointerMoved(to)],
        vec![press(to, false)],
    ] {
        frame(&ctx, events, |ui| {
            edited |= show(ui, &mut tree, &mut host, &options).edited;
        });
    }
    assert!(edited, "a divider drag is an edit");
    let r = root(&tree);
    assert!(
        share(&tree, r, a) > share(&tree, r, b),
        "the left pane grew"
    );
}

#[test]
fn panes_in_order_walk_the_tree_without_a_layout() {
    let (mut tree, a, b) = pair("order");
    let c = insert_beside(&mut tree, b, Side::Bottom, "c", 0.5).unwrap();
    let d = insert_beside(&mut tree, a, Side::Left, "d", 0.5).unwrap();
    assert_eq!(panes_in_order(&tree), vec![d, a, b, c], "no frame has run");

    let first = tree.tiles.insert_pane("t1");
    let second = tree.tiles.insert_pane("t2");
    let tabs = tree.tiles.insert_tab_tile(vec![first, second]);
    let r = root(&tree);
    if let Some(Tile::Container(row)) = tree.tiles.get_mut(r) {
        row.add_child(tabs);
    }
    assert_eq!(
        panes_in_order(&tree),
        vec![d, a, b, c, first],
        "the active tab only"
    );
    tree.set_visible(b, false);
    assert_eq!(
        panes_in_order(&tree),
        vec![d, a, c, first],
        "hidden tiles are skipped"
    );
    assert!(panes_in_order(&Tree::<&str>::empty(Id::unique("order_empty"))).is_empty());
}

/// Runs one frame and returns how soon egui asks for the next.
fn repaint_delay(ctx: &Context, mut f: impl FnMut(&mut Ui)) -> std::time::Duration {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        CentralPanel::default().show(ui, |ui| f(ui));
    });
    let delay = output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(std::time::Duration::MAX, |v| v.repaint_delay);
    output.drop_without_applying_deltas();
    delay
}

#[test]
fn a_frame_that_closes_a_pane_asks_for_the_next() {
    let ctx = Context::default();
    let (mut tree, _, b) = pair("repaint");
    let mut host = Host::default();
    let options = TilesOptions::default();
    for _ in 0..3 {
        repaint_delay(&ctx, |ui| {
            let _ = show(ui, &mut tree, &mut host, &options);
        });
    }
    let idle = repaint_delay(&ctx, |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    assert!(!idle.is_zero(), "a quiet frame asks for nothing");
    host.action = Some((b, PaneAction::Close));
    let closing = repaint_delay(&ctx, |ui| {
        let _ = show(ui, &mut tree, &mut host, &options);
    });
    assert!(closing.is_zero(), "the closed layout draws at once");
}
