//! A platform text editor that takes over the composer's text while it has focus.
//!
//! egui focus on the composer's text id stays the source of truth: gaining it begins a native
//! edit, losing it ends one. The native field's text and selection are fed through the same
//! reconcile, snap, popup and send paths as the egui text edit, and whatever those change is
//! pushed back. Ordinary typing is never pushed, so the platform keeps its composing word.

use std::hash::{Hash, Hasher};
use std::ops::Range;

use egui::{Color32, Context, FontId, Id, Rect, Response, Sense, SurrenderFocusOn, TextStyle, Ui, Vec2, vec2};

use super::super::palette::ChatPalette;
use super::state::{ComposerState, MentionSpan};
use super::{EditFrame, RELAYOUT_EPS, after_edit, chip_job, cursor_of, edit, store_cursor};

/// A platform text field that edits the composer's text in place of egui's text edit.
pub trait NativeEditor {
    /// Start editing `field`, ending any other native edit.
    fn begin(&self, ctx: &Context, field: NativeField);
    /// The native edit of `id`, or `None` when the platform is not editing it.
    fn poll(&self, ctx: &Context, id: Id) -> Option<NativeEdit>;
    /// Replace the native field's text, selection and styled runs.
    fn push(&self, ctx: &Context, id: Id, text: &str, selection: (usize, usize), spans: &[NativeSpan]);
    /// Put the native field over `rect` this frame.
    fn place(&self, ui: &mut Ui, id: Id, rect: Rect);
    /// End the native edit.
    fn end(&self, ctx: &Context);
}

/// What the platform needs to start editing the composer's text.
#[derive(Clone, Debug)]
pub struct NativeField {
    pub id: Id,
    pub text: String,
    /// Selection in chars.
    pub selection: (usize, usize),
    /// Text rect in points.
    pub rect: Rect,
    pub hint: String,
    pub font: FontId,
    pub margin: Vec2,
    pub text_color: Color32,
    pub hint_color: Color32,
    pub selection_color: Color32,
    pub caret_color: Color32,
    /// Rows the field grows to before it scrolls.
    pub max_rows: usize,
    pub spans: Vec<NativeSpan>,
}

/// A styled run of the native text, in chars.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeSpan {
    pub chars: Range<usize>,
    pub color: Color32,
    /// `TRANSPARENT` for none.
    pub background: Color32,
    pub underline: bool,
}

/// State of a native edit, as [`NativeEditor::poll`] reports it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativeEdit {
    pub text: String,
    /// Selection in chars.
    pub selection: (usize, usize),
    /// The platform changed the text or selection since the last poll.
    pub changed: bool,
    /// Content height in points, margins included.
    pub height: Option<f32>,
    /// The user left the field (Back, keyboard dismissed).
    pub blurred: bool,
}

/// Native edit bookkeeping kept in [`ComposerState`].
#[derive(Clone, Debug)]
pub(in crate::chat) struct NativeSync {
    pub(in crate::chat) active: bool,
    pub(in crate::chat) height: Option<f32>,
    /// Text, selection and chip-style signature the native field holds.
    seen: Option<(String, (usize, usize), u64)>,
    /// Text rect from the last frame.
    pub(in crate::chat) rect: Rect,
    /// Composer surface rect from the last frame; presses inside it keep the text focused.
    pub(in crate::chat) surface: Rect,
}

impl Default for NativeSync {
    fn default() -> Self {
        Self { active: false, height: None, seen: None, rect: Rect::NOTHING, surface: Rect::NOTHING }
    }
}

/// Margin around the text, matching egui's text edit.
pub(super) const MARGIN: Vec2 = vec2(4.0, 2.0);

/// Chip spans whose text still matches their target, with their resolved flag.
fn live_chips<'s>(
    text: &str,
    spans: &'s [MentionSpan],
    unresolved: &[bool],
) -> Vec<(&'s MentionSpan, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let mut out = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        let Range { start, end } = span.chars;
        if start < at || end > chars.len() || start > end {
            continue;
        }
        let shown: String = chars[start..end].iter().collect();
        if shown != edit::chip_text(&span.target) {
            continue;
        }
        out.push((span, unresolved.get(i).copied().unwrap_or(false)));
        at = end;
    }
    out
}

/// Chips as styled runs for the native field, coloured like [`chip_job`].
pub(super) fn native_spans(
    text: &str,
    spans: &[MentionSpan],
    unresolved: &[bool],
    p: &ChatPalette,
) -> Vec<NativeSpan> {
    live_chips(text, spans, unresolved)
        .into_iter()
        .map(|(span, dead)| NativeSpan {
            chars: span.chars.clone(),
            color: if dead { p.text_dim } else { p.mention_text },
            background: if dead { p.chip_fill } else { p.mention_fill },
            underline: dead,
        })
        .collect()
}

/// Order-sensitive hash of the chips' text and style, independent of where they sit.
fn style_sig(text: &str, spans: &[MentionSpan], unresolved: &[bool]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (span, dead) in live_chips(text, spans, unresolved) {
        edit::chip_text(&span.target).hash(&mut h);
        dead.hash(&mut h);
    }
    h.finish()
}

/// Applies the platform's edits to `state` before the frame's keys, popup and send run.
pub(super) fn sync_in(ctx: &Context, id: Id, state: &mut ComposerState, editor: &dyn NativeEditor) {
    let Some(native) = editor.poll(ctx, id) else {
        state.native.active = false;
        state.native.height = None;
        state.native.seen = None;
        return;
    };
    state.native.active = true;
    state.native.height = native.height;
    if native.blurred {
        ctx.memory_mut(|m| m.surrender_focus(id));
        state.refocus = false;
        state.refocus_again = false;
        editor.end(ctx);
        state.native = NativeSync { rect: state.native.rect, surface: state.native.surface, ..NativeSync::default() };
        return;
    }
    if !native.changed {
        return;
    }
    let old_text = state.text().to_owned();
    let old_spans = state.spans().to_vec();
    let old_sel = cursor_of(ctx, id);
    let sig = state.native.seen.as_ref().map_or(0, |s| s.2);
    if *state.buffer_mut() != native.text {
        state.buffer_mut().clone_from(&native.text);
    }
    store_cursor(ctx, id, native.selection.0, native.selection.1, None);
    after_edit(
        ctx,
        id,
        state,
        EditFrame { old_text: &old_text, old_spans: &old_spans, old_sel, undo: false, copying: false },
    );
    state.native.seen = Some((native.text, native.selection, sig));
    state.touch.track = true;
}

/// What [`sync_out`] needs from the frame.
pub(super) struct Out<'s> {
    pub(super) editable: bool,
    pub(super) hint: &'s str,
    pub(super) unresolved: &'s [bool],
    pub(super) max_h: f32,
    pub(super) menu_open: bool,
}

/// Begins, ends or updates the native edit to match egui focus and the composer's text.
pub(super) fn sync_out(ctx: &Context, ui: &Ui, id: Id, state: &mut ComposerState, editor: &dyn NativeEditor, f: Out<'_>) {
    let focused = f.editable && ctx.memory(|m| m.has_focus(id));
    let keep = state.refocus || state.refocus_again || f.menu_open;
    if !focused && !keep {
        if state.native.active {
            editor.end(ctx);
            state.native.active = false;
            state.native.height = None;
            state.native.seen = None;
        }
        return;
    }
    if !focused {
        return;
    }
    let p = ChatPalette::of(ui);
    let len = state.char_len();
    let selection = cursor_of(ctx, id).map_or((len, len), |(a, b)| (a.min(len), b.min(len)));
    let sig = style_sig(state.text(), state.spans(), f.unresolved);
    let spans = native_spans(state.text(), state.spans(), f.unresolved, &p);
    if !state.native.active {
        let font = TextStyle::Body.resolve(ui.style());
        let row_h = ui.fonts_mut(|fo| fo.row_height(&font));
        let visuals = ui.visuals();
        editor.begin(
            ctx,
            NativeField {
                id,
                text: state.text().to_owned(),
                selection,
                rect: state.native.rect,
                hint: f.hint.to_owned(),
                font,
                margin: MARGIN,
                text_color: p.text,
                hint_color: visuals.weak_text_color(),
                selection_color: visuals.selection.bg_fill,
                caret_color: visuals.text_cursor.stroke.color,
                max_rows: ((f.max_h - 2.0 * MARGIN.y) / row_h).floor().max(1.0) as usize,
                spans,
            },
        );
        state.native.active = true;
        state.native.seen = Some((state.text().to_owned(), selection, sig));
        return;
    }
    let now = (state.text().to_owned(), selection, sig);
    if state.native.seen.as_ref() != Some(&now) {
        editor.push(ctx, id, state.text(), selection, &spans);
        state.native.seen = Some(now);
    }
}

/// The text area while a native editor is set: the chips painted by egui until a tap focuses it,
/// then the native field placed over it.
pub(super) fn text_area(
    ui: &mut Ui,
    state: &mut ComposerState,
    editor: &dyn NativeEditor,
    a: Area<'_>,
) -> (Response, f32) {
    let p = ChatPalette::of(ui);
    let font = TextStyle::Body.resolve(ui.style());
    let row_h = ui.fonts_mut(|f| f.row_height(&font));
    let wrap = (a.rect.width() - 2.0 * MARGIN.x).max(1.0);
    let mut job = chip_job(state.text(), state.spans(), a.unresolved, &font, &p);
    job.wrap.max_width = wrap;
    let galley = ui.painter().layout_job(job);
    let min_h = row_h * a.rows as f32 + 2.0 * MARGIN.y;
    let content = match state.native.height.filter(|_| state.native.active) {
        Some(h) => h,
        None => galley.size().y.max(row_h) + 2.0 * MARGIN.y,
    };
    let h = content.clamp(min_h, a.max_h.max(min_h));
    let rect = Rect::from_min_size(a.rect.min, vec2(a.rect.width(), h));
    state.native.rect = rect;

    let keep = state.native.active
        && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| state.native.surface.contains(p)));
    let surrender = keep.then(|| {
        ui.ctx().options_mut(|o| std::mem::replace(&mut o.input_options.surrender_focus_on, SurrenderFocusOn::Never))
    });
    let sense = if a.editable { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, a.id, sense);
    if let Some(on) = surrender {
        ui.ctx().options_mut(|o| o.input_options.surrender_focus_on = on);
    }

    let origin = rect.min + MARGIN;
    if state.native.active {
        editor.place(ui, a.id, rect);
    } else {
        let painter = ui.painter_at(rect);
        if state.text().is_empty() {
            painter.text(origin, egui::Align2::LEFT_TOP, a.hint, font, ui.visuals().weak_text_color());
        } else {
            painter.galley(origin, galley.clone(), p.text);
        }
    }
    if a.editable && response.clicked() && !state.native.active {
        let caret = response
            .interact_pointer_pos()
            .map_or(state.char_len(), |pos| galley.cursor_from_pos(pos - origin).index.0)
            .min(state.char_len());
        store_cursor(ui.ctx(), a.id, caret, caret, None);
        ui.memory_mut(|m| m.request_focus(a.id));
    }
    state.touch.drawn = super::touch::text_hash(state.text());
    state.touch.track = false;
    if (h - state.text_h).abs() > RELAYOUT_EPS {
        state.text_h = h;
        ui.ctx().request_repaint();
    }
    (response, h)
}

/// The text area's inputs.
pub(super) struct Area<'s> {
    pub(super) id: Id,
    pub(super) rect: Rect,
    pub(super) hint: &'s str,
    pub(super) rows: usize,
    pub(super) max_h: f32,
    pub(super) editable: bool,
    pub(super) unresolved: &'s [bool],
}
