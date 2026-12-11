//! Splitting, moving and closing panes of an egui_tiles tree.

use std::collections::HashSet;

use egui::{Id, Rect};
use egui_tiles::{Container, Linear, LinearDir, SimplificationOptions, Tile, TileId, Tiles, Tree};

use super::Side;

/// Smallest share of a split either pane keeps.
const MIN_FRACTION: f32 = 0.05;

/// Clean-up for split panes without tab bars: lone and empty containers go, same-direction splits merge.
pub const SPLIT: SimplificationOptions = SimplificationOptions {
    prune_empty_tabs: true,
    prune_empty_containers: true,
    prune_single_child_tabs: true,
    prune_single_child_containers: true,
    all_panes_must_have_tabs: false,
    join_nested_linear_containers: true,
    flatten_tabs_in_tabs: true,
};

/// A tree `id` holding `pane` alone.
pub fn single<P>(id: Id, pane: P) -> Tree<P> {
    let mut tiles = Tiles::default();
    let root = tiles.insert_pane(pane);
    Tree::new(id, root, tiles)
}

/// The pane in `tile`.
pub fn pane_mut<P>(tree: &mut Tree<P>, tile: TileId) -> Option<&mut P> {
    match tree.tiles.get_mut(tile)? {
        Tile::Pane(pane) => Some(pane),
        Tile::Container(_) => None,
    }
}

/// Number of panes reachable from the root of `tree`, hidden tabs included.
pub fn pane_count<P>(tree: &Tree<P>) -> usize {
    let mut seen = HashSet::new();
    let mut stack: Vec<TileId> = tree.root.into_iter().collect();
    let mut count = 0;
    while let Some(tile) = stack.pop() {
        if !seen.insert(tile) {
            continue;
        }
        match tree.tiles.get(tile) {
            Some(Tile::Pane(_)) => count += 1,
            Some(Tile::Container(container)) => stack.extend(container.children().copied()),
            None => {}
        }
    }
    count
}

/// Panes that show, in tree order: depth first, children left to right and top to bottom, the active tab only.
pub fn panes_in_order<P>(tree: &Tree<P>) -> Vec<TileId> {
    let mut seen = HashSet::new();
    let mut panes = Vec::new();
    let mut stack: Vec<TileId> = tree.root.into_iter().collect();
    while let Some(tile) = stack.pop() {
        if !seen.insert(tile) || !tree.is_visible(tile) {
            continue;
        }
        match tree.tiles.get(tile) {
            Some(Tile::Pane(_)) => panes.push(tile),
            Some(Tile::Container(Container::Tabs(tabs))) => {
                stack.extend(tabs.active.or_else(|| tabs.children.first().copied()));
            }
            Some(Tile::Container(container)) => {
                stack.extend(container.children_vec().into_iter().rev());
            }
            None => {}
        }
    }
    panes
}

/// Panes the last `show` laid out, with their rects, top to bottom then left to right.
pub fn visible_panes<P>(tree: &Tree<P>) -> Vec<(TileId, Rect)> {
    let mut panes: Vec<(TileId, Rect)> = tree
        .active_tiles()
        .into_iter()
        .filter(|&id| matches!(tree.tiles.get(id), Some(Tile::Pane(_))))
        .filter_map(|id| Some((id, tree.tiles.rect(id)?)))
        .collect();
    panes.sort_by(|a, b| {
        a.1.top()
            .total_cmp(&b.1.top())
            .then(a.1.left().total_cmp(&b.1.left()))
    });
    panes
}

/// `Right` when `rect` splits into halves at least `min_half` wide, else `Bottom`.
pub fn open_side(rect: Rect, min_half: f32) -> Side {
    if rect.width() * 0.5 >= min_half {
        Side::Right
    } else {
        Side::Bottom
    }
}

/// Rescales the shares of `linear` to sum to its child count.
pub fn normalize_shares(linear: &mut Linear) {
    let total: f32 = linear.children.iter().map(|&c| linear.shares[c]).sum();
    if total > 0.0 && total.is_finite() {
        let k = linear.children.len() as f32 / total;
        for &c in &linear.children {
            linear.shares[c] *= k;
        }
    }
}

/// Puts the detached `tile` beside `target`, giving it `fraction` of `target`'s space.
fn place<P>(
    tree: &mut Tree<P>,
    tile: TileId,
    target: TileId,
    dir: LinearDir,
    before: bool,
    fraction: f32,
) {
    let f = fraction.clamp(MIN_FRACTION, 1.0 - MIN_FRACTION);
    let parent = tree.tiles.parent_of(target);
    if let Some(parent) = parent
        && let Some(Tile::Container(Container::Linear(linear))) = tree.tiles.get_mut(parent)
        && linear.dir == dir
        && let Some(i) = linear.children.iter().position(|&c| c == target)
    {
        let share = linear.shares[target];
        linear.children.insert(if before { i } else { i + 1 }, tile);
        linear.shares.set_share(target, share * (1.0 - f));
        linear.shares.set_share(tile, share * f);
        normalize_shares(linear);
        return;
    }
    let pair = if before {
        [tile, target]
    } else {
        [target, tile]
    };
    let first = if before { f } else { 1.0 - f };
    let wrapper = tree
        .tiles
        .insert_container(Linear::new_binary(dir, pair, first));
    match parent {
        Some(parent) => {
            if let Some(Tile::Container(container)) = tree.tiles.get_mut(parent)
                && container.replace_child(target, wrapper).is_none()
            {
                log::warn!("{target:?} is missing from its parent {parent:?}");
            }
        }
        None => tree.root = Some(wrapper),
    }
}

/// Whether `tile` is the root of `tree` or a child of one of its containers.
fn attached<P>(tree: &Tree<P>, tile: TileId) -> bool {
    tree.tiles.get(tile).is_some()
        && (tree.root == Some(tile) || tree.tiles.parent_of(tile).is_some())
}

/// Adds `pane` on `side` of `target` with `fraction` of its space; hands `pane` back for the centre or a target outside `tree`.
pub fn insert_beside<P>(
    tree: &mut Tree<P>,
    target: TileId,
    side: Side,
    pane: P,
    fraction: f32,
) -> Result<TileId, P> {
    let Some(dir) = side.dir() else {
        return Err(pane);
    };
    if !attached(tree, target) {
        return Err(pane);
    }
    let tile = tree.tiles.insert_pane(pane);
    place(tree, tile, target, dir, side.before(), fraction);
    Ok(tile)
}

/// Moves the pane `moved` to `side` of `target` and simplifies with `options`; false when nothing moved.
pub fn move_beside<P>(
    tree: &mut Tree<P>,
    moved: TileId,
    target: TileId,
    side: Side,
    fraction: f32,
    options: &SimplificationOptions,
) -> bool {
    let Some(dir) = side.dir() else {
        return false;
    };
    let movable = matches!(tree.tiles.get(moved), Some(Tile::Pane(_)));
    if moved == target || !movable || !attached(tree, target) {
        return false;
    }
    let Some(from) = tree.tiles.parent_of(moved) else {
        return false;
    };
    if let Some(mut tile) = tree.tiles.remove(from) {
        if let Tile::Container(container) = &mut tile {
            container.remove_child(moved);
            if let Container::Tabs(tabs) = container {
                tabs.ensure_active(&tree.tiles);
            }
        }
        tree.tiles.insert(from, tile);
    }
    place(tree, moved, target, dir, side.before(), fraction);
    tree.simplify(options);
    true
}

/// Removes the pane `tile`, hands its space to a neighbour, simplifies with `options` and returns the pane.
pub fn close_pane<P>(
    tree: &mut Tree<P>,
    tile: TileId,
    options: &SimplificationOptions,
) -> Option<P> {
    if !matches!(tree.tiles.get(tile), Some(Tile::Pane(_))) {
        return None;
    }
    if let Some(parent) = tree.tiles.parent_of(tile)
        && let Some(Tile::Container(Container::Linear(linear))) = tree.tiles.get_mut(parent)
        && let Some(i) = linear.children.iter().position(|&c| c == tile)
    {
        let heir = if i > 0 {
            linear.children.get(i - 1)
        } else {
            linear.children.get(1)
        }
        .copied();
        if let Some(heir) = heir {
            let share = linear.shares[tile];
            linear.shares[heir] += share;
        }
    }
    let removed = tree.remove_recursively(tile);
    if tree.root == Some(tile) {
        tree.root = None;
    }
    tree.simplify(options);
    removed.into_iter().find_map(|t| match t {
        Tile::Pane(pane) => Some(pane),
        Tile::Container(_) => None,
    })
}
