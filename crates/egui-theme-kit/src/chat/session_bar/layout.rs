//! Width classes of the bars and the pure geometry behind them.

use egui::Rangef;

use super::ViewItem;
use super::parts::severity;
use crate::chat::types::{MessageNav, Tone};

/// Width, in control heights, from which the title card shows every row in full.
const FULL_W: f32 = 31.5;
/// Width, in control heights, from which the title card keeps its chips and buttons inline.
const ELIDED_W: f32 = 23.0;
/// Width, in control heights, from which the title card keeps a two-line header.
const COMPACT_W: f32 = 17.5;
/// Width, in control heights, under which the app bar folds its switches into a menu.
pub(super) const APP_BAR_FOLD_W: f32 = 24.0;

/// How the session title card lays out at a width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BarLayout {
    /// Every row; the subtitle wraps.
    Full,
    /// The subtitle is cut to one line.
    Elided,
    /// Chips and buttons move into an overflow menu.
    Folded,
    /// One title line; the subtitle shows on tap and the jump drops its label.
    Compact,
}

impl BarLayout {
    /// The layout for `width` points at a control height of `control_h`.
    pub fn for_width(width: f32, control_h: f32) -> Self {
        let units = width / control_h.max(1.0);
        if units >= FULL_W {
            Self::Full
        } else if units >= ELIDED_W {
            Self::Elided
        } else if units >= COMPACT_W {
            Self::Folded
        } else {
            Self::Compact
        }
    }

    /// `cap` where it shows less than `self`, else `self`.
    pub(super) fn at_most(self, cap: Option<Self>) -> Self {
        match cap {
            Some(cap) if cap.rank() < self.rank() => cap,
            _ => self,
        }
    }

    /// How much the layout shows: Compact 0 up to Full 3.
    fn rank(self) -> u8 {
        match self {
            Self::Compact => 0,
            Self::Folded => 1,
            Self::Elided => 2,
            Self::Full => 3,
        }
    }

    /// Whether chips and buttons move into the overflow menu.
    pub fn folds(self) -> bool {
        matches!(self, Self::Folded | Self::Compact)
    }

    /// Whether the header is a single title line.
    pub fn compact(self) -> bool {
        self == Self::Compact
    }
}

/// Which parts of the title row show inline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RowPlan {
    /// The view menu shows its label; otherwise its icon, count and caret.
    pub view_label: bool,
    pub status_label: bool,
    pub nav_label: bool,
    /// The session buttons sit in the row; otherwise in More.
    pub buttons: bool,
    /// The detail and Thinking switches sit in the row; otherwise in More.
    pub view_group: bool,
    /// Leading buttons, view menu, buttons, More and close move to a row above the title.
    pub split: bool,
}

impl RowPlan {
    /// What `layout` shows before the title's room is measured.
    pub fn defaults(layout: BarLayout) -> Self {
        Self {
            view_label: true,
            status_label: !layout.compact(),
            nav_label: !layout.compact(),
            buttons: !layout.folds(),
            view_group: layout == BarLayout::Full,
            split: false,
        }
    }
}

/// Widths of the title row's parts; zero for an absent part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct RowWidths {
    /// Space between neighbouring buttons.
    pub spacing: f32,
    /// Space between groups.
    pub gap: f32,
    /// Leading buttons and the spacing between them.
    pub leading: f32,
    /// View trigger with its label, and with its icon alone.
    pub view: f32,
    pub view_slim: f32,
    /// Status dot alone, and the dot with the label at its reserved width.
    pub status: f32,
    pub status_label: f32,
    /// Jump buttons and counter, and the jump label on its own.
    pub nav: f32,
    pub nav_label: f32,
    /// The rule between the jump group and the buttons.
    pub rule: f32,
    /// Session buttons, and trailing buttons, each with the spacing between them.
    pub buttons: f32,
    pub trailing: f32,
    /// The detail and Thinking switches with the gap between them.
    pub view_group: f32,
    /// Sides of the More and close buttons.
    pub more: f32,
    pub close: f32,
    /// More shows whatever else folds, for folded chips or Rename.
    pub more_always: bool,
}

/// Sum of the non-zero `parts` with `gap` between neighbours.
fn join(parts: &[f32], gap: f32) -> f32 {
    let shown: Vec<f32> = parts.iter().copied().filter(|w| *w > 0.0).collect();
    shown.iter().sum::<f32>() + gap * shown.len().saturating_sub(1) as f32
}

impl RowWidths {
    /// Whether `plan` folds anything into More.
    pub fn shows_more(&self, plan: &RowPlan) -> bool {
        self.more_always
            || (self.view_group > 0.0 && !plan.view_group)
            || (self.buttons > 0.0 && !plan.buttons)
    }

    fn view_w(&self, plan: &RowPlan) -> f32 {
        if plan.view_label {
            self.view
        } else {
            self.view_slim
        }
    }

    fn status_w(&self, plan: &RowPlan) -> f32 {
        if plan.status_label {
            self.status_label
        } else {
            self.status
        }
    }

    /// Jump buttons, counter and the label when `plan` shows it.
    pub fn nav_w(&self, plan: &RowPlan) -> f32 {
        if self.nav > 0.0 && plan.nav_label && self.nav_label > 0.0 {
            self.nav + self.spacing + self.nav_label
        } else {
            self.nav
        }
    }

    /// Session buttons, trailing buttons, More and close as `plan` shows them.
    pub fn controls_w(&self, plan: &RowPlan) -> f32 {
        let buttons = if plan.buttons { self.buttons } else { 0.0 };
        let more = if self.shows_more(plan) {
            self.more
        } else {
            0.0
        };
        join(&[buttons, self.trailing, more, self.close], self.spacing)
    }

    /// Leading buttons and the view menu.
    pub fn lead_w(&self, plan: &RowPlan) -> f32 {
        join(&[self.leading, self.view_w(plan)], self.gap)
    }

    /// The left group of the title row.
    pub fn left_w(&self, plan: &RowPlan) -> f32 {
        if plan.split {
            self.status_w(plan)
        } else {
            join(&[self.lead_w(plan), self.status_w(plan)], self.gap)
        }
    }

    /// The right group of the title row.
    pub fn right_w(&self, plan: &RowPlan) -> f32 {
        let nav = self.nav_w(plan);
        if plan.split {
            return nav;
        }
        let controls = self.controls_w(plan);
        let mut w = controls;
        if nav > 0.0 {
            if controls > 0.0 {
                w += 2.0 * self.spacing + self.rule;
            }
            w += nav;
        }
        let group = if plan.view_group {
            self.view_group
        } else {
            0.0
        };
        join(&[w, group], self.gap)
    }

    /// Room the title gets between the groups of a row `avail` wide.
    pub fn title_room(&self, avail: f32, plan: &RowPlan) -> f32 {
        avail - self.left_w(plan) - self.right_w(plan) - 2.0 * self.gap
    }

    /// Whether the row above the title fits `avail` with the view menu as `plan` shows it.
    fn row_above_fits(&self, avail: f32, plan: &RowPlan) -> bool {
        let lead = self.lead_w(plan);
        let controls = self.controls_w(plan);
        let between = if lead > 0.0 && controls > 0.0 {
            self.gap
        } else {
            0.0
        };
        lead + between + controls <= avail
    }
}

/// What the title row of `layout` shows at `avail` points wide: the switches and the jump label fold until the title gets `title_min`, the view label once the title gets less than `split_min` with it, and the chrome moves to a row above once the folded title gets less than `split_min`.
pub(super) fn row_plan(
    layout: BarLayout,
    avail: f32,
    w: &RowWidths,
    title_min: f32,
    split_min: f32,
) -> RowPlan {
    let mut plan = RowPlan::defaults(layout);
    let fits = |plan: &RowPlan| w.title_room(avail, plan) >= title_min;
    if fits(&plan) {
        return plan;
    }
    if plan.view_group && w.view_group > 0.0 {
        plan.view_group = false;
        if fits(&plan) {
            return plan;
        }
    }
    if plan.nav_label && w.nav > 0.0 && w.nav_label > 0.0 {
        plan.nav_label = false;
        if fits(&plan) {
            return plan;
        }
    }
    if w.view > 0.0 {
        if w.title_room(avail, &plan) >= split_min {
            return plan;
        }
        plan.view_label = false;
        if fits(&plan) {
            return plan;
        }
    }
    if w.title_room(avail, &plan) >= split_min {
        return plan;
    }
    if w.leading + w.view + w.trailing + w.close > 0.0 {
        plan.split = true;
        let labelled = RowPlan {
            view_label: true,
            ..plan
        };
        plan.view_label = w.view > 0.0 && w.row_above_fits(avail, &labelled);
    }
    plan
}

/// Span of a title between groups `left_w` and `right_w` wide: centred on `row` while that leaves `min_w`, else the room between them.
pub(super) fn title_span(row: Rangef, left_w: f32, right_w: f32, gap: f32, min_w: f32) -> Rangef {
    let side = left_w.max(right_w) + gap;
    let centred = Rangef::new(row.min + side, row.max - side);
    if centred.span() >= min_w {
        return centred;
    }
    let min = row.min + left_w + gap;
    let max = row.max - right_w - gap;
    Rangef::new(min, max.max(min))
}

/// Count of leading `widths` that fit `avail` with `gap` between them, keeping `reserve` for a more button when some are left out.
pub(super) fn fit_count(widths: &[f32], gap: f32, avail: f32, reserve: f32) -> usize {
    let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    if total <= avail {
        return widths.len();
    }
    let room = avail - reserve - gap;
    let mut used = 0.0;
    let mut count = 0;
    for w in widths {
        let next = used + if count > 0 { gap } else { 0.0 } + w;
        if next > room {
            break;
        }
        used = next;
        count += 1;
    }
    count
}

/// Counter of the jump group: `n/N`, or `–/N` while none of the user's messages is in view.
pub(super) fn nav_text(nav: MessageNav) -> String {
    match nav.current {
        Some(i) => format!("{}/{}", (i + 1).min(nav.total), nav.total),
        None => format!("\u{2013}/{}", nav.total),
    }
}

/// Whether the previous and next steps lead anywhere, counting messages beyond the loaded ones.
pub(super) fn nav_steps(nav: MessageNav) -> (bool, bool) {
    let (prev, next) = match nav.current {
        _ if nav.total == 0 => (false, false),
        Some(i) => (i > 0, i + 1 < nav.total),
        None => (true, true),
    };
    (prev || nav.more_before, next || nav.more_after)
}

/// Sum of the badges of `items` and the most urgent tone among the non-zero ones.
pub(super) fn badge_total<V>(items: &[ViewItem<'_, V>]) -> Option<(u32, Tone)> {
    items
        .iter()
        .filter_map(|i| i.badge.filter(|n| *n > 0).map(|n| (n, i.tone)))
        .fold(None, |acc, (n, tone)| match acc {
            None => Some((n, tone)),
            Some((sum, top)) => {
                let top = if severity(tone) > severity(top) {
                    tone
                } else {
                    top
                };
                Some((sum.saturating_add(n), top))
            }
        })
}
