//! Headless frames through the composer with a fake native editor in place of the text edit.

use std::cell::RefCell;

use egui::{Context, Event, Id, Key, Modifiers, Pos2, RawInput, Rect, vec2};

use super::*;
use crate::chat::mention::{MentionCandidate, MentionRef};

const SALT: &str = "native-composer";

fn candidates(_: &str, _: usize) -> Vec<MentionCandidate> {
    vec![MentionCandidate {
        target: MentionRef::new("session", "desk/1", "Fix scroll"),
        detail: "desk".into(),
        status: None,
        section: None,
    }]
}

#[derive(Default)]
struct Field {
    active: Option<Id>,
    text: String,
    selection: (usize, usize),
    changed: bool,
    blurred: bool,
    height: Option<f32>,
    begins: Vec<NativeField>,
    pushes: Vec<(String, (usize, usize), Vec<NativeSpan>)>,
    ends: usize,
    placed: Option<Rect>,
}

/// Records what the composer asks of the platform; tests play the user's edits into it.
#[derive(Default)]
struct Fake(RefCell<Field>);

impl Fake {
    fn type_text(&self, text: &str, cursor: usize) {
        let mut f = self.0.borrow_mut();
        f.text = text.to_owned();
        f.selection = (cursor, cursor);
        f.changed = true;
    }
}

impl NativeEditor for Fake {
    fn begin(&self, _: &Context, field: NativeField) {
        let mut f = self.0.borrow_mut();
        f.active = Some(field.id);
        f.text.clone_from(&field.text);
        f.selection = field.selection;
        f.begins.push(field);
    }

    fn poll(&self, _: &Context, id: Id) -> Option<NativeEdit> {
        let mut f = self.0.borrow_mut();
        (f.active == Some(id)).then(|| NativeEdit {
            text: f.text.clone(),
            selection: f.selection,
            changed: std::mem::take(&mut f.changed),
            height: f.height,
            blurred: std::mem::take(&mut f.blurred),
        })
    }

    fn push(&self, _: &Context, id: Id, text: &str, selection: (usize, usize), spans: &[NativeSpan]) {
        let mut f = self.0.borrow_mut();
        assert_eq!(f.active, Some(id), "push without an active edit");
        f.text = text.to_owned();
        f.selection = selection;
        f.pushes.push((text.to_owned(), selection, spans.to_vec()));
    }

    fn place(&self, _: &mut Ui, _: Id, rect: Rect) {
        self.0.borrow_mut().placed = Some(rect);
    }

    fn end(&self, _: &Context) {
        let mut f = self.0.borrow_mut();
        f.active = None;
        f.ends += 1;
    }
}

struct Harness {
    ctx: Context,
    state: ComposerState,
    fake: Fake,
}

impl Harness {
    /// A composer with the fake editor, focused so the native edit has begun.
    fn focused() -> Self {
        let mut h = Self { ctx: Context::default(), state: ComposerState::default(), fake: Fake::default() };
        h.frame(Vec::new());
        h.ctx.memory_mut(|m| m.request_focus(Composer::text_id(SALT)));
        h.frame(Vec::new());
        h
    }

    fn frame(&mut self, events: Vec<Event>) -> ComposerResponse {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..RawInput::default()
        };
        let mut response = None;
        let (state, fake) = (&mut self.state, &self.fake);
        let mentions = candidates;
        let mut out = self.ctx.run_ui(raw, |ui| {
            let composer = Composer::new(SALT)
                .enter(EnterBehavior::Newline)
                .touch(true)
                .mentions(&mentions)
                .native(fake);
            response = Some(composer.show(ui, state));
        });
        out.textures_delta.clear();
        response.expect("composer drawn")
    }

    /// The user's edit reaches the composer on the next frame.
    fn type_text(&mut self, text: &str, cursor: usize) -> ComposerResponse {
        self.fake.type_text(text, cursor);
        self.frame(Vec::new())
    }

    fn pushes(&self) -> usize {
        self.fake.0.borrow().pushes.len()
    }

    fn last_push(&self) -> (String, (usize, usize), Vec<NativeSpan>) {
        self.fake.0.borrow().pushes.last().cloned().expect("a push")
    }

    fn focused_now(&self) -> bool {
        self.ctx.memory(|m| m.has_focus(Composer::text_id(SALT)))
    }
}

#[test]
fn focus_begins_one_native_edit_over_the_text() {
    let mut h = Harness::focused();
    h.frame(Vec::new());
    let f = h.fake.0.borrow();
    assert_eq!(f.begins.len(), 1);
    assert_eq!(f.begins[0].id, Composer::text_id(SALT));
    assert!(f.begins[0].rect.is_positive(), "began with no rect");
    assert!(f.placed.is_some(), "the field was not placed");
}

#[test]
fn ordinary_typing_is_never_pushed_back() {
    let mut h = Harness::focused();
    h.type_text("h", 1);
    h.type_text("hello", 5);
    h.type_text("hello there", 11);
    assert_eq!(h.state.text(), "hello there");
    assert_eq!(h.pushes(), 0, "typing reset the platform's composing word");
}

#[test]
fn a_picked_mention_is_pushed_as_a_styled_chip() {
    let mut h = Harness::focused();
    h.type_text("ask @fi", 7);
    h.frame(Vec::new());
    assert!(h.state.popup.is_some(), "popup should open from the native cursor");
    let r = h.frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(r.accepted_suggestion);
    h.frame(Vec::new());
    let (text, selection, spans) = h.last_push();
    assert_eq!(text, "ask @Fix scroll ");
    assert_eq!(selection, (16, 16));
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].chars, 4..15);

    let before = h.pushes();
    h.type_text("ask @Fix scroll now", 19);
    assert_eq!(h.state.spans().len(), 1, "the chip was lost");
    assert_eq!(h.pushes(), before, "typing after a chip was pushed");
}

#[test]
fn deleting_into_a_chip_removes_it_whole_and_pushes_the_result() {
    let mut h = Harness::focused();
    h.state.set_wire(&format!("ask {} ", crate::chat::encode(&MentionRef::new("session", "desk/1", "Fix scroll"))));
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert_eq!(h.state.text(), "ask @Fix scroll ");
    h.type_text("ask @Fix scroll", 15);
    h.type_text("ask @Fix scrol", 14);
    assert_eq!(h.state.text(), "ask ");
    assert!(h.state.spans().is_empty());
    let (text, selection, spans) = h.last_push();
    assert_eq!((text.as_str(), selection), ("ask ", (4, 4)));
    assert!(spans.is_empty());
}

#[test]
fn sending_clears_the_native_text_and_keeps_editing() {
    let mut h = Harness::focused();
    h.type_text("ship it", 7);
    let r = h.frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    assert!(matches!(r.action, Some(ComposerAction::Send { .. })), "got {:?}", r.action);
    h.frame(Vec::new());
    let (text, selection, _) = h.last_push();
    assert_eq!((text.as_str(), selection), ("", (0, 0)));
    assert!(h.fake.0.borrow().active.is_some(), "send ended the native edit");
}

#[test]
fn leaving_the_field_ends_the_edit_and_drops_focus() {
    let mut h = Harness::focused();
    h.fake.0.borrow_mut().blurred = true;
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(!h.focused_now());
    let f = h.fake.0.borrow();
    assert!(f.active.is_none());
    assert_eq!(f.begins.len(), 1, "a blurred edit began again");
}

#[test]
fn losing_egui_focus_ends_the_edit() {
    let mut h = Harness::focused();
    h.ctx.memory_mut(|m| m.surrender_focus(Composer::text_id(SALT)));
    h.frame(Vec::new());
    assert_eq!(h.fake.0.borrow().ends, 1);
    assert!(h.fake.0.borrow().active.is_none());
}

#[test]
fn the_text_area_grows_to_the_native_height() {
    let mut h = Harness::focused();
    let one = h.state.text_h;
    h.fake.0.borrow_mut().height = Some(one * 3.0);
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!((h.state.text_h - one * 3.0).abs() < 0.5, "{} vs {}", h.state.text_h, one * 3.0);
}

#[test]
fn the_composer_draws_no_text_actions_of_its_own() {
    let mut h = Harness::focused();
    h.type_text("words", 5);
    let r = h.frame(Vec::new());
    assert!(!r.provides_text_actions);
}

fn click(at: Pos2) -> [Vec<Event>; 2] {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    [vec![Event::PointerMoved(at), button(true)], vec![button(false)]]
}

#[test]
fn a_tap_elsewhere_in_the_composer_keeps_editing_and_one_outside_ends_it() {
    let mut h = Harness::focused();
    h.type_text("hi", 2);
    let surface = h.state.native.surface;
    let text = h.state.native.rect;
    let inside = Pos2::new(surface.right() - 4.0, surface.top() + 4.0);
    assert!(surface.contains(inside) && !text.contains(inside));
    for events in click(inside) {
        h.frame(events);
    }
    h.frame(Vec::new());
    assert!(h.focused_now(), "a tap on the composer's controls dropped focus");
    assert!(h.fake.0.borrow().active.is_some(), "a tap on the composer's controls ended the edit");

    for events in click(Pos2::new(surface.center().x, surface.top() - 40.0)) {
        h.frame(events);
    }
    h.frame(Vec::new());
    assert!(!h.focused_now());
    assert!(h.fake.0.borrow().active.is_none(), "a tap outside the composer kept editing");
}
