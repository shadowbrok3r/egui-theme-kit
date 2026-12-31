//! Finding text in what a transcript painted, and marking it.

use egui::{Pos2, Rect, Shape, epaint::ClippedShape};

/// Lowercase of `c` where that is one character, so that positions stay the same.
fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Where `needle` begins in `hay`, one after the other; both are folded.
fn starts(hay: &[char], needle: &[char]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0;
    while !needle.is_empty() && at + needle.len() <= hay.len() {
        if hay[at..at + needle.len()] == *needle {
            found.push(at);
            at += needle.len();
        } else {
            at += 1;
        }
    }
    found
}

/// How often `query` stands in `text`, whatever its case.
pub fn count_text(text: &str, query: &str) -> usize {
    let fold_all = |s: &str| s.chars().map(fold).collect::<Vec<_>>();
    starts(&fold_all(text), &fold_all(query)).len()
}

/// One place where the text was found: a rectangle per line it stands on, in the order they are read.
#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub rects: Vec<Rect>,
    pub clip: Rect,
    /// Index of the shape among those searched.
    pub shape: usize,
}

impl Hit {
    pub fn top(&self) -> Pos2 {
        self.rects[0].min
    }
}

/// The places in `shapes` where `query` is painted.
pub(crate) fn hits<'a>(shapes: impl Iterator<Item = &'a ClippedShape>, query: &str) -> Vec<Hit> {
    let needle: Vec<char> = query.chars().map(fold).collect();
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    for (n, clipped) in shapes.enumerate() {
        within(&clipped.shape, clipped.clip_rect, n, &needle, &mut out);
    }
    out
}

fn within(shape: &Shape, clip: Rect, n: usize, needle: &[char], out: &mut Vec<Hit>) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                within(shape, clip, n, needle, out);
            }
        }
        Shape::Text(text) if text.angle == 0.0 => {
            let mut chars = Vec::new();
            let mut places: Vec<(usize, Rect)> = Vec::new();
            for (r, row) in text.galley.rows.iter().enumerate() {
                let from = text.pos + row.pos.to_vec2();
                for glyph in &row.row.glyphs {
                    chars.push(fold(glyph.chr));
                    places.push((r, glyph.logical_rect().translate(from.to_vec2())));
                }
                if row.ends_with_newline {
                    chars.push('\n');
                    places.push((r, Rect::from_min_size(from, egui::Vec2::ZERO)));
                }
            }
            for at in starts(&chars, needle) {
                let mut rects: Vec<Rect> = Vec::new();
                let mut row = None;
                for &(r, rect) in &places[at..at + needle.len()] {
                    match rects.last_mut() {
                        Some(last) if row == Some(r) => *last = last.union(rect),
                        _ => rects.push(rect),
                    }
                    row = Some(r);
                }
                out.push(Hit {
                    rects,
                    clip,
                    shape: n,
                });
            }
        }
        _ => {}
    }
}
