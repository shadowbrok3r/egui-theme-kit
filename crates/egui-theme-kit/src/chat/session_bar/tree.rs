//! Connectors of nested session rows, drawn like the `tree` command.

/// Deepest level a guide tracks; deeper rows draw at this level.
pub const MAX_DEPTH: u8 = 31;

/// The connector one row draws, from its place among the rows shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TreeGuide {
    /// Nesting level; zero for a root row.
    pub depth: u8,
    /// No later sibling follows, so the elbow stops at this row.
    pub last: bool,
    /// Bit `l` is set when the column of level `l` continues past this row.
    pub rails: u32,
    /// The next row shown is this row's child.
    pub parent: bool,
}

impl TreeGuide {
    /// Whether the column of `level` (1-based) carries on through this row.
    pub fn rail(&self, level: u8) -> bool {
        level < 32 && self.rails & (1 << level) != 0
    }
}

/// Depths listed parent before children, each at most one deeper than the row above.
pub fn normalize(depths: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(depths.len());
    let mut prev: Option<u8> = None;
    for &d in depths {
        let d = d.min(MAX_DEPTH).min(prev.map_or(0, |p| p + 1));
        out.push(d);
        prev = Some(d);
    }
    out
}

/// Guides of rows at `depths`, which must already be [`normalize`]d.
pub fn guides(depths: &[u8]) -> Vec<TreeGuide> {
    let mut out = vec![TreeGuide::default(); depths.len()];
    // `open[l]`: a later row sits at level `l` before any shallower row.
    let mut open = [false; MAX_DEPTH as usize + 2];
    for (i, &d) in depths.iter().enumerate().rev() {
        let level = d as usize;
        let rails = (1..level)
            .filter(|&l| open[l])
            .fold(0_u32, |acc, l| acc | (1 << l));
        out[i] = TreeGuide {
            depth: d,
            last: !open[level],
            rails,
            parent: depths.get(i + 1).is_some_and(|&next| next > d),
        };
        open[level] = true;
        open[level + 1..].iter_mut().for_each(|o| *o = false);
    }
    out
}

/// For each row, the index just past its last descendant.
pub fn subtree_ends(depths: &[u8]) -> Vec<usize> {
    let mut ends = vec![depths.len(); depths.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (i, &d) in depths.iter().enumerate() {
        while let Some(&top) = stack.last() {
            if depths[top] >= d {
                ends[top] = i;
                stack.pop();
            } else {
                break;
            }
        }
        stack.push(i);
    }
    ends
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Renders guides as `tree` prints them, one prefix per row.
    fn draw(depths: &[u8]) -> Vec<String> {
        guides(&normalize(depths))
            .iter()
            .map(|g| {
                let mut s = String::new();
                for l in 1..g.depth {
                    s.push_str(if g.rail(l) { "│   " } else { "    " });
                }
                if g.depth > 0 {
                    s.push_str(if g.last { "└── " } else { "├── " });
                }
                s
            })
            .collect()
    }

    #[test]
    fn guides_match_the_tree_command() {
        let rows = draw(&[0, 1, 2, 2, 1, 2, 0, 1]);
        assert_eq!(
            rows,
            [
                "",
                "├── ",
                "│   ├── ",
                "│   └── ",
                "└── ",
                "    └── ",
                "",
                "└── ",
            ]
        );
    }

    #[test]
    fn parents_know_their_children_follow() {
        let g = guides(&[0, 1, 1, 0]);
        assert_eq!(
            g.iter().map(|g| g.parent).collect::<Vec<_>>(),
            [true, false, false, false]
        );
    }

    #[test]
    fn orphans_and_jumps_are_clamped_under_the_row_above() {
        assert_eq!(normalize(&[2, 3, 0, 4]), [0, 1, 0, 1]);
    }

    #[test]
    fn subtrees_end_at_the_next_row_as_shallow() {
        assert_eq!(subtree_ends(&[0, 1, 2, 1, 0, 0]), [4, 3, 3, 4, 5, 6]);
    }
}
