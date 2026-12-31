//! Drawing context shared by transcript rows, cards and boards for one frame.

use std::collections::HashMap;

use egui::{FontFamily, FontId, Id, Rect, Response, TextStyle, Ui};

use super::TranscriptOptions;
use crate::chat::icons::ChatIcons;
use crate::chat::mention::{MentionRef, MentionSource, Resolution};
use crate::chat::palette::ChatPalette;
use crate::chat::types::{ChatAction, ClockFormat, TimeFormat, UnixMs};
use crate::controls::{Metrics, Tokens};

/// Clock labels used when the app sets no formatter.
static DEFAULT_CLOCK: ClockFormat = ClockFormat {
    utc_offset_min: 0,
    hour24: true,
};

/// Fonts rows draw with, resolved from the `Ui` style.
#[derive(Clone, Debug)]
pub(crate) struct Fonts {
    pub body: FontId,
    pub small: FontId,
    pub mono: FontId,
    /// Body size at the medium weight.
    pub strong: FontId,
}

impl Fonts {
    pub fn of(ui: &Ui) -> Self {
        let style = ui.style();
        Self {
            body: TextStyle::Body.resolve(style),
            small: TextStyle::Small.resolve(style),
            mono: TextStyle::Monospace.resolve(style),
            strong: crate::controls::medium_font(ui, TextStyle::Body),
        }
    }

    /// `font` at the semibold weight when it is proportional.
    pub fn bold(ui: &Ui, font: &FontId) -> FontId {
        if font.family == FontFamily::Proportional {
            crate::controls::semibold_font_sized(ui, font.size)
        } else {
            font.clone()
        }
    }
}

/// A small spinner tinted `color` centred in `rect`, without moving the cursor.
pub(crate) fn spinner_at(ui: &mut Ui, rect: egui::Rect, color: egui::Color32) {
    ui.place(rect, |ui: &mut Ui| {
        crate::controls::tinted_spinner(ui, crate::controls::SpinnerSize::Sm, color)
    });
}

/// Labels of mention targets, refreshed when the stamp changes.
#[derive(Clone, Default)]
struct ResolveCache {
    stamp: u64,
    labels: HashMap<String, Resolution>,
}

/// How a mention chip is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MentionView {
    pub label: String,
    /// The target resolved, or no source was given to check it.
    pub known: bool,
    pub clickable: bool,
}

/// Colours, fonts, options and collected actions for one frame of chat drawing.
pub(crate) struct RowCx<'a> {
    /// Base id that row and item ids derive from.
    pub id: Id,
    pub p: ChatPalette,
    pub t: Tokens,
    pub m: Metrics,
    pub icons: ChatIcons,
    pub f: Fonts,
    pub touch: bool,
    /// Labels may be selected with the pointer.
    pub selectable: bool,
    /// Clicks of this press stopped a fling and are ignored.
    pub suppress: bool,
    pub options: TranscriptOptions,
    pub time_format: &'a dyn TimeFormat,
    pub mentions: Option<&'a dyn MentionSource>,
    /// Stamp of the mention labels; `None` resolves again every pass.
    pub mention_stamp: Option<u64>,
    pub agent_lines: Option<&'a dyn super::AgentLines>,
    pub actions: Vec<ChatAction>,
    /// Screen tops of the pieces drawn in the current row, by piece id.
    pub marks: Vec<(u64, f32)>,
    /// What is really visible, where a row is drawn in full to find text in it.
    pub view: Option<Rect>,
    /// Key of the entry whose place is asked for, and where it was drawn from top to bottom.
    pub seek: Option<(String, Option<egui::Rangef>)>,
    /// Header lines that stay in view over what they open, with the index of the first shape of each.
    pub pins: Vec<(Rect, usize)>,
    /// Screen height that is to be the top of the view, after a header that stayed in view closed what is above it, and how much that was.
    pub settle: Option<(f32, f32)>,
    /// How much of the top of the view such lines take from what is drawn now.
    pub inset: f32,
}

impl<'a> RowCx<'a> {
    pub fn new(ui: &Ui, id: Id) -> Self {
        let touch = ui.input(|i| i.has_touch_screen());
        Self {
            id,
            p: ChatPalette::of(ui),
            t: Tokens::get(ui.ctx()),
            m: Metrics::get(ui.ctx()),
            icons: ChatIcons::get(ui.ctx()),
            f: Fonts::of(ui),
            touch,
            selectable: ui.style().interaction.selectable_labels && !touch,
            suppress: false,
            options: TranscriptOptions::default(),
            time_format: &DEFAULT_CLOCK,
            mentions: None,
            mention_stamp: None,
            agent_lines: None,
            actions: Vec::new(),
            marks: Vec::new(),
            view: None,
            seek: None,
            pins: Vec::new(),
            settle: None,
            inset: 0.0,
        }
    }

    /// Whether `response` was clicked by a tap that counts.
    pub fn tapped(&self, response: &Response) -> bool {
        response.clicked() && !self.suppress
    }

    /// Draws `line` of the entry `key` by the app, which goes by what is visible.
    pub fn show_line(&self, ui: &mut Ui, lines: &dyn super::AgentLines, key: &str, line: &str) {
        let clip = ui.clip_rect();
        if let Some(view) = self.view {
            ui.set_clip_rect(clip.intersect(view));
        }
        let pinned = super::pinned_id();
        ui.data_mut(|d| d.insert_temp(pinned, self.inset));
        lines.show(ui, key, line);
        ui.data_mut(|d| d.remove::<f32>(pinned));
        ui.set_clip_rect(clip);
    }

    /// Lets the app draw `lines` of the entry `key` as one; whether it did.
    pub fn show_run(
        &self,
        ui: &mut Ui,
        app: &dyn super::AgentLines,
        key: &str,
        lines: &[&str],
    ) -> bool {
        let clip = ui.clip_rect();
        if let Some(view) = self.view {
            ui.set_clip_rect(clip.intersect(view));
        }
        let pinned = super::pinned_id();
        ui.data_mut(|d| d.insert_temp(pinned, self.inset));
        let drawn = app.show_run(ui, key, lines);
        ui.data_mut(|d| d.remove::<f32>(pinned));
        ui.set_clip_rect(clip);
        drawn
    }

    /// Offers to copy `text` in the menu of `response`.
    pub fn copy_menu(&mut self, response: &Response, text: impl FnOnce() -> String) {
        let mut asked = false;
        response.context_menu(|ui| {
            if ui.button("Copy").clicked() {
                asked = true;
                ui.close();
            }
        });
        if asked {
            let text = text();
            response.ctx.copy_text(text.clone());
            self.actions.push(ChatAction::Copied(text));
        }
    }

    /// Where a header line `h` tall stays in view, `below` other such lines, over what it opened
    /// down to `bottom`; `None` while it is in view itself.
    pub fn pin(&self, ui: &Ui, header: Rect, bottom: f32, below: f32) -> Option<Rect> {
        let top = self.view.unwrap_or(ui.clip_rect()).top() + below;
        let shown = header.top() < top - 0.5 && bottom > top + header.height() / 2.0;
        shown.then(|| {
            header.translate(egui::vec2(
                0.0,
                top.min(bottom - header.height()) - header.top(),
            ))
        })
    }

    /// Paints what a header line that stays in view lies on.
    pub fn pin_plate(&mut self, ui: &Ui, rect: Rect) {
        let first = ui.painter().add(egui::Shape::Noop);
        self.pins.push((rect, first.0));
        let plate = rect.expand2(egui::vec2(1.0, 0.0));
        // Themes with glass have fills that let what is below through.
        let base = ui.visuals().panel_fill.to_opaque();
        ui.painter().rect_filled(plate, 0.0, base);
        ui.painter().rect_filled(plate, 0.0, self.p.popup_fill);
        ui.painter().hline(
            plate.x_range(),
            plate.bottom(),
            egui::Stroke::new(1.0, self.p.separator),
        );
    }

    /// Places `text` on the clipboard and reports it.
    pub fn copy(&mut self, ui: &Ui, text: String) {
        ui.ctx().copy_text(text.clone());
        self.actions.push(ChatAction::Copied(text));
    }

    /// The short label of `t`.
    pub fn time(&self, t: UnixMs) -> String {
        self.time_format
            .label(t, self.options.now.or_else(UnixMs::now))
    }

    /// Height of one row of `font`.
    pub fn row_h(ui: &Ui, font: &FontId) -> f32 {
        ui.ctx().fonts_mut(|f| f.row_height(font))
    }

    /// How a mention of `m` is drawn; agent-authored chips click only when they resolve.
    pub fn mention(&self, ui: &Ui, m: &MentionRef, user: bool) -> MentionView {
        let Some(source) = self.mentions else {
            return MentionView {
                label: m.label.clone(),
                known: true,
                clickable: user,
            };
        };
        match self.resolve(ui, source, m) {
            Resolution::Label(label) => MentionView {
                label,
                known: true,
                clickable: true,
            },
            Resolution::Missing => MentionView {
                label: m.label.clone(),
                known: false,
                clickable: false,
            },
            Resolution::Unknown => MentionView {
                label: m.label.clone(),
                known: true,
                clickable: user,
            },
        }
    }

    fn resolve(&self, ui: &Ui, source: &dyn MentionSource, m: &MentionRef) -> Resolution {
        let cache_id = self.id.with("egui_theme_kit.chat.mention_labels");
        let stamp = self
            .mention_stamp
            .unwrap_or_else(|| ui.ctx().cumulative_pass_nr());
        let target = m.target();
        let hit = ui.ctx().data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<ResolveCache>(cache_id);
            if cache.stamp != stamp {
                cache.stamp = stamp;
                cache.labels.clear();
            }
            cache.labels.get(&target).cloned()
        });
        if let Some(hit) = hit {
            return hit;
        }
        let label = source.resolve(m);
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<ResolveCache>(cache_id)
                .labels
                .insert(target, label.clone());
        });
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::mention::MentionCandidate;
    use std::cell::Cell;

    struct Counting<'c> {
        calls: &'c Cell<u32>,
    }

    impl MentionSource for Counting<'_> {
        fn suggest(&self, _query: &str, _limit: usize) -> Vec<MentionCandidate> {
            Vec::new()
        }

        fn resolve(&self, target: &MentionRef) -> Resolution {
            self.calls.set(self.calls.get() + 1);
            Resolution::found((target.id == "1").then(|| "Renamed".to_owned()))
        }
    }

    #[test]
    fn mentions_resolve_once_per_stamp_and_unknown_agent_chips_do_not_click() {
        let ctx = egui::Context::default();
        let calls = Cell::new(0);
        let source = Counting { calls: &calls };
        let known = MentionRef::new("session", "1", "Old name");
        let unknown = MentionRef::new("session", "2", "Spoof");
        for _ in 0..3 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let mut rc = RowCx::new(ui, Id::unique("mention-test"));
                rc.mentions = Some(&source);
                rc.mention_stamp = Some(7);
                let view = rc.mention(ui, &known, false);
                assert_eq!(view.label, "Renamed");
                assert!(view.clickable);
                let spoof = rc.mention(ui, &unknown, false);
                assert!(!spoof.known && !spoof.clickable);
                assert_eq!(spoof.label, "Spoof");
            });
            out.textures_delta.clear();
        }
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn a_source_that_does_not_resolve_draws_chips_as_without_one() {
        let ctx = egui::Context::default();
        let suggest_only = |_: &str, _: usize| Vec::<MentionCandidate>::new();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let mut rc = RowCx::new(ui, Id::unique("mention-test-3"));
            rc.mentions = Some(&suggest_only);
            let m = MentionRef::new("session", "1", "A");
            let user = rc.mention(ui, &m, true);
            assert!(user.known && user.clickable);
            assert_eq!(user.label, "A");
            assert!(!rc.mention(ui, &m, false).clickable);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn without_a_source_only_user_chips_click() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let rc = RowCx::new(ui, Id::unique("mention-test-2"));
            let m = MentionRef::new("session", "1", "A");
            assert!(rc.mention(ui, &m, true).clickable);
            assert!(!rc.mention(ui, &m, false).clickable);
        });
        out.textures_delta.clear();
    }
}
