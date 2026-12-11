use std::borrow::Cow;

use egui::{
    CentralPanel, Context, DragAndDrop, Event, FontDefinitions, Id, IdSalt, Key, Modifiers,
    PointerButton, Pos2, Rangef, RawInput, Rect, Shape, Style, TextStyle, Ui, vec2,
};

use super::layout::{
    RowPlan, RowWidths, badge_total, fit_count, nav_steps, nav_text, row_plan, title_span,
};
use super::sessions::{row_id, row_matches};
use super::title_card::{owner_of, start_rename};
use super::tree::TreeGuide;
use super::*;
use crate::chat::types::{ClockFormat, CowStr, MessageNav, NavStep, SessionStatus, Tone, UnixMs};
use crate::controls::{icons, text_galley};
use crate::fonts;
use crate::metrics::{self, Density};

fn context() -> Context {
    let ctx = Context::default();
    let mut definitions = FontDefinitions::default();
    fonts::install(&mut definitions);
    ctx.set_fonts(definitions);
    metrics::set_density(&ctx, Density::Regular);
    metrics::install_overlaid_style(&ctx, Style::default());
    ctx
}

fn input(width: f32, events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 600.0))),
        events,
        ..Default::default()
    }
}

/// Runs one frame `width` wide and returns every painted text with its rect.
fn frame(
    ctx: &Context,
    width: f32,
    events: Vec<Event>,
    mut f: impl FnMut(&mut Ui),
) -> Vec<(String, Rect)> {
    let mut full = ctx.run_ui(input(width, events), |ui| {
        CentralPanel::default().show(ui, |ui| f(ui));
    });
    full.textures_delta.clear();
    full.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect())),
            _ => None,
        })
        .collect()
}

fn press(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Clicks at `p` over two frames `width` wide.
fn click(ctx: &Context, width: f32, p: Pos2, mut f: impl FnMut(&mut Ui)) {
    frame(
        ctx,
        width,
        vec![Event::PointerMoved(p), press(p, true)],
        &mut f,
    );
    frame(ctx, width, vec![press(p, false)], &mut f);
}

fn has(texts: &[(String, Rect)], text: &str) -> bool {
    texts.iter().any(|(t, _)| t == text)
}

fn rect_of(texts: &[(String, Rect)], text: &str) -> Rect {
    texts
        .iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{text:?} was not painted"))
}

fn bar_id(ui: &Ui) -> Id {
    ui.make_persistent_id(IdSalt::new("bar"))
}

fn list_id(ui: &Ui) -> Id {
    ui.make_persistent_id(IdSalt::new("list"))
}

static MODELS: [CowStr<'static>; 2] = [Cow::Borrowed("gpt-5"), Cow::Borrowed("o3")];

const TITLE: &str = "Fix the scroll jump";
const SUBTITLE: &str = "desk \u{b7} ~/src/engine";

fn chips() -> Vec<OptionChip<'static, &'static str>> {
    vec![
        OptionChip::new("model", "Model", "gpt-5").kind(ChipKind::Menu {
            options: &MODELS,
            selected: Some(0),
        }),
        OptionChip::new("context", "Context", "42%").kind(ChipKind::Meter {
            fraction: 0.42,
            action: Some("Compact".into()),
        }),
        OptionChip::new("auto", "Auto", "On").kind(ChipKind::Toggle { on: true }),
        OptionChip::new("host", "Host", "DESK-01").tone(Tone::Info),
    ]
}

fn buttons() -> Vec<BarButton<'static, &'static str>> {
    vec![BarButton::new("files", icons::FILE, "Files").badge(2)]
}

/// Draws the sample title card and returns its action.
fn sample_bar(
    ui: &mut Ui,
    chips: &[OptionChip<'static, &'static str>],
    buttons: &[BarButton<'static, &'static str>],
    nav: MessageNav,
) -> Option<SessionBarAction<&'static str>> {
    SessionBar::new("bar", TITLE)
        .status(SessionStatus::Working, None)
        .subtitle(SUBTITLE)
        .renamable(true)
        .chips(chips)
        .buttons(buttons)
        .nav(nav)
        .show(ui)
}

const NAV: MessageNav = MessageNav::new(Some(1), 3);

#[test]
fn layouts_follow_the_width_in_control_heights() {
    assert_eq!(BarLayout::for_width(800.0, 24.0), BarLayout::Full);
    assert_eq!(BarLayout::for_width(700.0, 24.0), BarLayout::Elided);
    assert_eq!(BarLayout::for_width(500.0, 24.0), BarLayout::Folded);
    assert_eq!(BarLayout::for_width(380.0, 24.0), BarLayout::Compact);
    assert_eq!(BarLayout::for_width(800.0, 40.0), BarLayout::Folded);
    assert!(BarLayout::Folded.folds() && BarLayout::Compact.folds());
    assert!(!BarLayout::Elided.folds() && BarLayout::Compact.compact());
}

#[test]
fn the_title_centres_on_the_row_until_the_groups_crowd_it() {
    let row = Rangef::new(0.0, 600.0);
    let centred = title_span(row, 80.0, 200.0, 8.0, 100.0);
    assert_eq!((centred.min, centred.max), (208.0, 392.0));
    let between = title_span(row, 80.0, 300.0, 8.0, 100.0);
    assert_eq!((between.min, between.max), (88.0, 292.0));
    let squeezed = title_span(Rangef::new(0.0, 100.0), 80.0, 80.0, 8.0, 100.0);
    assert_eq!(squeezed.span(), 0.0);
}

#[test]
fn chips_that_do_not_fit_leave_room_for_the_more_button() {
    assert_eq!(fit_count(&[50.0, 50.0, 50.0], 10.0, 170.0, 24.0), 3);
    assert_eq!(fit_count(&[50.0, 50.0, 50.0], 10.0, 160.0, 24.0), 2);
    assert_eq!(fit_count(&[50.0, 50.0, 50.0], 10.0, 100.0, 24.0), 1);
    assert_eq!(fit_count(&[50.0], 10.0, 20.0, 24.0), 0);
    assert_eq!(fit_count(&[], 10.0, 0.0, 24.0), 0);
}

#[test]
fn the_counter_reads_one_based_and_the_ends_stop_the_steps() {
    let at = MessageNav::new;
    assert_eq!(nav_text(at(Some(1), 3)), "2/3");
    assert_eq!(nav_text(at(None, 3)), "\u{2013}/3");
    assert_eq!(nav_steps(at(Some(0), 3)), (false, true));
    assert_eq!(nav_steps(at(Some(2), 3)), (true, false));
    assert_eq!(nav_steps(at(None, 3)), (true, true));
    assert_eq!(nav_steps(at(None, 0)), (false, false));
}

#[test]
fn the_view_badge_sums_counts_in_the_most_urgent_tone() {
    let items = [
        ViewItem::new(0, "Chats").badge(2, Tone::Warn),
        ViewItem::new(1, "Inbox").badge(3, Tone::Error),
        ViewItem::new(2, "Board").badge(0, Tone::Error),
        ViewItem::new(3, "Logs"),
    ];
    assert_eq!(badge_total(&items), Some((5, Tone::Error)));
    assert_eq!(badge_total(&items[2..]), None);
}

#[test]
fn search_matches_the_title_or_the_subtitle() {
    assert!(row_matches("", "Anything", ""));
    assert!(row_matches("scrl", "Fix the scroll jump", ""));
    assert!(row_matches("engine", "Fix", "desk ~/src/engine"));
    assert!(!row_matches("zzz", "Fix the scroll jump", "desk"));
}

#[test]
fn a_wide_card_shows_every_row_with_the_title_centred() {
    let ctx = context();
    let (chips, buttons) = (chips(), buttons());
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, 900.0, Vec::new(), |ui| {
            let _ = sample_bar(ui, &chips, &buttons, NAV);
        });
    }
    for text in [
        TITLE,
        SUBTITLE,
        "Working",
        "Your messages",
        "2/3",
        "gpt-5",
        "42%",
        "DESK-01",
    ] {
        assert!(has(&texts, text), "{text:?} missing");
    }
    let title = rect_of(&texts, TITLE);
    assert!((title.center().x - 450.0).abs() < 2.0, "{title:?}");
    assert!(rect_of(&texts, "gpt-5").top() > rect_of(&texts, SUBTITLE).top());
}

#[test]
fn a_folded_card_moves_chips_into_the_menu_and_a_compact_one_drops_labels() {
    let ctx = context();
    let (chips, buttons) = (chips(), buttons());
    let mut folded = Vec::new();
    for _ in 0..2 {
        folded = frame(&ctx, 500.0, Vec::new(), |ui| {
            let _ = sample_bar(ui, &chips, &buttons, NAV);
        });
    }
    assert!(has(&folded, "Your messages") && has(&folded, "Working"));
    assert!(!has(&folded, "gpt-5"));
    let mut compact = Vec::new();
    for _ in 0..2 {
        compact = frame(&ctx, 360.0, Vec::new(), |ui| {
            let _ = sample_bar(ui, &chips, &buttons, NAV);
        });
    }
    assert!(has(&compact, TITLE) && has(&compact, "2/3"));
    for text in ["Your messages", "Working", SUBTITLE, "gpt-5"] {
        assert!(!has(&compact, text), "{text:?} shown when compact");
    }
}

#[test]
fn tapping_a_compact_title_shows_the_subtitle() {
    let ctx = context();
    let mut title = Rect::NOTHING;
    for _ in 0..2 {
        let texts = frame(&ctx, 360.0, Vec::new(), |ui| {
            let _ = sample_bar(ui, &[], &[], NAV);
        });
        title = rect_of(&texts, TITLE);
    }
    click(&ctx, 360.0, title.center(), |ui| {
        let _ = sample_bar(ui, &[], &[], NAV);
    });
    let texts = frame(&ctx, 360.0, Vec::new(), |ui| {
        let _ = sample_bar(ui, &[], &[], NAV);
    });
    assert!(has(&texts, SUBTITLE));
}

/// Clicks the widget `part` of the sample card and returns the card's actions.
fn click_part(nav: MessageNav, part: impl Fn(Id) -> Id) -> Vec<SessionBarAction<&'static str>> {
    let ctx = context();
    let (chips, buttons) = (chips(), buttons());
    let mut target = None;
    for _ in 0..2 {
        frame(&ctx, 900.0, Vec::new(), |ui| {
            target = Some(part(bar_id(ui)));
            let _ = sample_bar(ui, &chips, &buttons, nav);
        });
    }
    let id = target.expect("the frame ran");
    let rect = ctx
        .read_response(id)
        .map(|r| r.rect)
        .expect("the part was drawn");
    let mut actions = Vec::new();
    click(&ctx, 900.0, rect.center(), |ui| {
        actions.extend(sample_bar(ui, &chips, &buttons, nav));
    });
    actions
}

#[test]
fn jump_buttons_report_steps_and_stop_at_the_ends() {
    assert_eq!(
        click_part(NAV, |id| id.with("nav_prev")),
        vec![SessionBarAction::Nav(NavStep::Prev)]
    );
    assert_eq!(
        click_part(NAV, |id| id.with("nav_next")),
        vec![SessionBarAction::Nav(NavStep::Next)]
    );
    let first = MessageNav::new(Some(0), 3);
    assert!(click_part(first, |id| id.with("nav_prev")).is_empty());
}

#[test]
fn steps_past_the_loaded_messages_stay_enabled_when_more_exist() {
    let at = MessageNav::new;
    assert_eq!(nav_steps(at(Some(0), 3).more(true, false)), (true, true));
    assert_eq!(nav_steps(at(Some(2), 3).more(false, true)), (true, true));
    assert_eq!(nav_steps(at(Some(0), 1).more(true, false)), (true, false));
    assert_eq!(nav_steps(at(None, 0).more(true, false)), (true, false));
    assert_eq!(nav_steps(at(None, 0).more(false, true)), (false, true));
    assert_eq!(nav_steps(at(None, 0).more(true, true)), (true, true));
    assert_eq!(nav_steps(MessageNav::default()), (false, false));
}

#[test]
fn stepping_past_the_ends_reports_the_step_for_the_app_to_seek() {
    let first = MessageNav::new(Some(0), 3).more(true, false);
    assert_eq!(
        click_part(first, |id| id.with("nav_prev")),
        vec![SessionBarAction::Nav(NavStep::Prev)]
    );
    let last = MessageNav::new(Some(2), 3).more(false, true);
    assert_eq!(
        click_part(last, |id| id.with("nav_next")),
        vec![SessionBarAction::Nav(NavStep::Next)]
    );
    let none = MessageNav::new(None, 0).more(true, true);
    assert_eq!(
        click_part(none, |id| id.with("nav_prev")),
        vec![SessionBarAction::Nav(NavStep::Prev)]
    );
    assert_eq!(
        click_part(none, |id| id.with("nav_next")),
        vec![SessionBarAction::Nav(NavStep::Next)]
    );
    assert!(click_part(MessageNav::new(None, 0), |id| id.with("nav_next")).is_empty());
}

#[test]
fn chips_and_buttons_report_their_ids() {
    assert_eq!(
        click_part(NAV, |id| id.with(("chip", 2))),
        vec![SessionBarAction::ChipToggle {
            id: "auto",
            on: false
        }]
    );
    assert_eq!(
        click_part(NAV, |id| id.with(("button", 0))),
        vec![SessionBarAction::Button("files")]
    );
    assert!(click_part(NAV, |id| id.with(("chip", 3))).is_empty());
}

#[test]
fn renaming_commits_on_enter_and_cancels_on_escape() {
    let run = |finish: Key| {
        let ctx = context();
        let mut actions = Vec::new();
        let mut draw = |ui: &mut Ui, start: bool| {
            if start {
                start_rename(ui, bar_id(ui), TITLE, owner_of(None, TITLE));
            }
            actions.extend(sample_bar(ui, &[], &[], NAV));
        };
        frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, true));
        frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, false));
        let typed = vec![Event::Text("Renamed".into())];
        frame(&ctx, 900.0, typed, |ui| draw(ui, false));
        frame(&ctx, 900.0, vec![key(finish)], |ui| draw(ui, false));
        let texts = frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, false));
        (actions, has(&texts, TITLE))
    };
    let (committed, _) = run(Key::Enter);
    assert!(
        matches!(committed.as_slice(), [SessionBarAction::Rename(name)] if name.contains("Renamed")),
        "{committed:?}"
    );
    let (cancelled, title_back) = run(Key::Escape);
    assert!(cancelled.is_empty(), "{cancelled:?}");
    assert!(title_back);
}

#[test]
fn a_rename_draft_is_dropped_when_the_card_shows_another_session() {
    let ctx = context();
    let mut actions = Vec::new();
    let mut draw = |ui: &mut Ui, session: &str, start: bool| {
        if start {
            start_rename(ui, bar_id(ui), TITLE, egui::util::hash("a"));
        }
        let bar = SessionBar::<&str>::new("bar", TITLE)
            .renamable(true)
            .session(session);
        actions.extend(bar.show(ui));
    };
    frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, "a", true));
    frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, "a", false));
    let typed = vec![Event::Text("Disk check".into())];
    frame(&ctx, 900.0, typed, |ui| draw(ui, "a", false));
    let texts = frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, "b", false));
    assert!(has(&texts, TITLE));
    frame(&ctx, 900.0, vec![key(Key::Enter)], |ui| {
        draw(ui, "b", false)
    });
    frame(&ctx, 900.0, Vec::new(), |ui| draw(ui, "b", false));
    assert!(actions.is_empty(), "{actions:?}");
}

#[test]
fn an_error_callout_dismisses() {
    let ctx = context();
    let draw = |ui: &mut Ui| {
        SessionBar::<&str>::new("bar", TITLE)
            .error("Relay offline")
            .show(ui)
    };
    let mut target = None;
    for _ in 0..2 {
        let texts = frame(&ctx, 900.0, Vec::new(), |ui| {
            target = Some(bar_id(ui).with("dismiss"));
            let _ = draw(ui);
        });
        assert!(has(&texts, "Relay offline"));
    }
    let rect = target
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .expect("the dismiss button was drawn");
    let mut actions = Vec::new();
    click(&ctx, 900.0, rect.center(), |ui| actions.extend(draw(ui)));
    assert_eq!(actions, vec![SessionBarAction::DismissError]);
}

fn views() -> [ViewItem<'static, u8>; 3] {
    [
        ViewItem::new(0, "Chats")
            .icon(icons::LIST)
            .badge(2, Tone::Warn),
        ViewItem::new(1, "Inbox").badge(3, Tone::Error),
        ViewItem::new(2, "Board"),
    ]
}

/// Draws the sample app bar and returns its action.
fn sample_app_bar(
    ui: &mut Ui,
    views: &[ViewItem<'static, u8>],
    detail: &mut DetailLevel,
    thinking: &mut bool,
) -> Option<AppBarAction<u8, &'static str>> {
    ChatAppBar::new("app")
        .view(ViewMenu::new(0, views))
        .detail(detail)
        .thinking(thinking)
        .show(ui, |_| {})
}

#[test]
fn the_app_bar_reports_detail_and_thinking_changes() {
    let ctx = context();
    let views = views();
    let (mut detail, mut thinking) = (DetailLevel::Simple, true);
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, 900.0, Vec::new(), |ui| {
            let _ = sample_app_bar(ui, &views, &mut detail, &mut thinking);
        });
    }
    for text in ["Chats", "5", "Simple", "Detailed", "Thinking"] {
        assert!(has(&texts, text), "{text:?} missing");
    }
    let mut actions = Vec::new();
    click(&ctx, 900.0, rect_of(&texts, "Thinking").center(), |ui| {
        actions.extend(sample_app_bar(ui, &views, &mut detail, &mut thinking));
    });
    assert_eq!(actions, vec![AppBarAction::Thinking(false)]);
    assert!(!thinking);
    actions.clear();
    click(&ctx, 900.0, rect_of(&texts, "Detailed").center(), |ui| {
        actions.extend(sample_app_bar(ui, &views, &mut detail, &mut thinking));
    });
    assert_eq!(actions, vec![AppBarAction::Detail(DetailLevel::Detailed)]);
    assert_eq!(detail, DetailLevel::Detailed);
}

#[test]
fn a_narrow_app_bar_folds_its_switches_into_a_menu() {
    let ctx = context();
    let views = views();
    let (mut detail, mut thinking) = (DetailLevel::Simple, true);
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, 400.0, Vec::new(), |ui| {
            let _ = sample_app_bar(ui, &views, &mut detail, &mut thinking);
        });
    }
    assert!(has(&texts, "Chats"));
    for text in ["Simple", "Detailed", "Thinking"] {
        assert!(!has(&texts, text), "{text:?} shown when narrow");
    }
}

#[test]
fn a_session_row_shows_two_lines_and_its_marks() {
    let ctx = context();
    let mut height = 0.0;
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, 400.0, Vec::new(), |ui| {
            height = SessionItem::new(TITLE)
                .subtitle(SUBTITLE)
                .status(SessionStatus::Waiting)
                .updated("14:05")
                .unread(3)
                .badge("Inbox", Tone::Info)
                .show(ui)
                .rect
                .height();
        });
    }
    for text in [TITLE, SUBTITLE, "14:05", "3", "Inbox"] {
        assert!(has(&texts, text), "{text:?} missing");
    }
    assert!(rect_of(&texts, SUBTITLE).top() >= rect_of(&texts, TITLE).bottom() - 1.0);
    assert!(rect_of(&texts, "14:05").right() <= 400.0);
    assert!(height >= 30.0, "{height}");
}

fn list_rows() -> Vec<SessionRow<'static, u32>> {
    vec![
        SessionRow::new(1, TITLE)
            .subtitle(SUBTITLE)
            .status(SessionStatus::Working)
            .updated(UnixMs(1_763_647_500_000)),
        SessionRow::new(2, "Port the composer").unread(4),
        SessionRow::new(3, "Desk").kind(RowKind::Manager),
    ]
}

/// Draws the sample session list and returns its action.
fn sample_list(
    ui: &mut Ui,
    sections: &[SessionSection<'_, u32>],
    query: &mut String,
) -> Option<SessionListAction<u32, u8>> {
    let format = ClockFormat::default();
    SessionList::new("list", sections)
        .search(query)
        .time_format(&format, Some(UnixMs(1_763_647_500_000)))
        .show(ui)
}

#[test]
fn the_session_list_filters_by_search_and_opens_a_clicked_row() {
    let ctx = context();
    let rows = list_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let mut query = String::new();
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, 400.0, Vec::new(), |ui| {
            let _ = sample_list(ui, &sections, &mut query);
        });
    }
    assert!(texts.iter().any(|(t, _)| t.starts_with("Today")));
    for text in [TITLE, "Port the composer", "Desk", "Manager", "14:05", "4"] {
        assert!(has(&texts, text), "{text:?} missing");
    }
    let mut target = None;
    frame(&ctx, 400.0, Vec::new(), |ui| {
        target = Some(row_id(list_id(ui), &2_u32));
        let _ = sample_list(ui, &sections, &mut query);
    });
    let rect = target
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .expect("the row was drawn");
    let mut actions = Vec::new();
    click(&ctx, 400.0, rect.center(), |ui| {
        actions.extend(sample_list(ui, &sections, &mut query));
    });
    assert_eq!(actions, vec![SessionListAction::Open(2)]);

    query = "compo".to_owned();
    let texts = frame(&ctx, 400.0, Vec::new(), |ui| {
        let _ = sample_list(ui, &sections, &mut query);
    });
    assert!(has(&texts, "Port the composer"));
    assert!(!has(&texts, TITLE) && !has(&texts, "Desk"));
}

#[test]
fn icon_only_lists_draw_no_text() {
    let ctx = context();
    let rows = list_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, 60.0, Vec::new(), |ui| {
            let _ = SessionList::<u32, u8>::new("list", &sections)
                .icon_only(true)
                .show(ui);
        });
    }
    for text in [TITLE, "Manager"] {
        assert!(!has(&texts, text), "{text:?} shown when icon-only");
    }
    assert!(!texts.iter().any(|(t, _)| t.starts_with("Today")));
    assert!(has(&texts, "4"), "the unread count stays on the dot");
}

#[test]
fn row_menus_hide_and_disable_entries_per_row() {
    let ctx = context();
    let rows = list_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let menu = [
        MenuEntry {
            id: 1_u8,
            label: "Close".into(),
            icon: None,
            danger: false,
        },
        MenuEntry {
            id: 2_u8,
            label: "Take over".into(),
            icon: None,
            danger: false,
        },
    ];
    let state = |key: &u32, item: &u8| match (key, item) {
        (1, 1) => MenuEntryState::Hidden,
        (1, 2) => MenuEntryState::Disabled,
        _ => MenuEntryState::Shown,
    };
    let actions = std::cell::RefCell::new(Vec::new());
    let target = std::cell::Cell::new(None);
    let draw = |ui: &mut Ui| {
        target.set(Some(row_id(list_id(ui), &1_u32)));
        actions.borrow_mut().extend(
            SessionList::new("list", &sections)
                .row_menu(&menu)
                .row_menu_state(&state)
                .show(ui),
        );
    };
    frame(&ctx, 400.0, Vec::new(), draw);
    let rect = target
        .get()
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .expect("the row was drawn");
    let p = rect.center();
    let secondary = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(
        &ctx,
        400.0,
        vec![Event::PointerMoved(p), secondary(true)],
        draw,
    );
    frame(&ctx, 400.0, vec![secondary(false)], draw);
    let texts = frame(&ctx, 400.0, Vec::new(), draw);
    assert!(has(&texts, "Take over"), "{texts:?}");
    assert!(!has(&texts, "Close"));
    assert!(!has(&texts, "Mention in chat"));
    click(&ctx, 400.0, rect_of(&texts, "Take over").center(), draw);
    assert!(actions.borrow().is_empty(), "{:?}", actions.borrow());
}

/// Runs one frame `width` wide and returns every painted shape.
fn frame_shapes(
    ctx: &Context,
    width: f32,
    events: Vec<Event>,
    mut f: impl FnMut(&mut Ui),
) -> Vec<Shape> {
    let mut full = ctx.run_ui(input(width, events), |ui| {
        CentralPanel::default().show(ui, |ui| f(ui));
    });
    full.textures_delta.clear();
    full.shapes.into_iter().map(|s| s.shape).collect()
}

fn shape_texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect())),
            _ => None,
        })
        .collect()
}

type Draw<'d> = dyn FnMut(&mut Ui) -> Option<SessionBarAction<&'static str>> + 'd;

/// Clicks the widget `part` of the card `draw` paints `width` wide; returns the card's actions.
fn click_in(
    width: f32,
    draw: &mut Draw<'_>,
    part: impl Fn(Id) -> Id,
) -> Vec<SessionBarAction<&'static str>> {
    let ctx = context();
    let mut target = None;
    for _ in 0..2 {
        frame(&ctx, width, Vec::new(), |ui| {
            target = Some(part(bar_id(ui)));
            let _ = draw(ui);
        });
    }
    let rect = target
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .expect("the part was drawn");
    let mut actions = Vec::new();
    click(&ctx, width, rect.center(), |ui| actions.extend(draw(ui)));
    actions
}

/// Opens the menu of the card's `part`, clicks the row reading `row`; returns the open menu's shapes and the actions.
fn pick_in_menu(
    width: f32,
    draw: &mut Draw<'_>,
    part: impl Fn(Id) -> Id,
    row: &str,
) -> (Vec<Shape>, Vec<SessionBarAction<&'static str>>) {
    let ctx = context();
    let mut target = None;
    for _ in 0..2 {
        frame(&ctx, width, Vec::new(), |ui| {
            target = Some(part(bar_id(ui)));
            let _ = draw(ui);
        });
    }
    let rect = target
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .expect("the menu button was drawn");
    click(&ctx, width, rect.center(), |ui| {
        let _ = draw(ui);
    });
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes = frame_shapes(&ctx, width, Vec::new(), |ui| {
            let _ = draw(ui);
        });
    }
    let texts = shape_texts(&shapes);
    let mut actions = Vec::new();
    click(&ctx, width, rect_of(&texts, row).center(), |ui| {
        actions.extend(draw(ui));
    });
    (shapes, actions)
}

#[test]
fn a_disabled_button_ignores_clicks_inline_and_in_the_overflow_menu() {
    let off = [BarButton::new("files", icons::FILE, "Files").enabled(false)];
    let on = [BarButton::new("files", icons::FILE, "Files")];
    assert!(on[0].enabled);
    let draw = |buttons: &[BarButton<'static, &'static str>]| {
        let buttons = buttons.to_vec();
        move |ui: &mut Ui| sample_bar(ui, &[], &buttons, NAV)
    };
    assert!(click_in(900.0, &mut draw(&off), |id| id.with(("button", 0))).is_empty());
    assert_eq!(
        click_in(900.0, &mut draw(&on), |id| id.with(("button", 0))),
        vec![SessionBarAction::Button("files")]
    );
    let (_, picked) = pick_in_menu(500.0, &mut draw(&off), |id| id.with("more"), "Files");
    assert!(picked.is_empty(), "{picked:?}");
    let (_, picked) = pick_in_menu(500.0, &mut draw(&on), |id| id.with("more"), "Files");
    assert_eq!(picked, vec![SessionBarAction::Button("files")]);
}

fn meter_chip(enabled: bool) -> [OptionChip<'static, &'static str>; 1] {
    [OptionChip::new("context", "Context", "42%")
        .kind(ChipKind::Meter {
            fraction: 0.42,
            action: Some("Compact".into()),
        })
        .action_enabled(enabled)]
}

#[test]
fn a_greyed_meter_action_shows_but_does_not_fire() {
    for (enabled, folded) in [(false, false), (true, false), (false, true), (true, true)] {
        let chips = meter_chip(enabled);
        let mut draw = |ui: &mut Ui| sample_bar(ui, &chips, &[], NAV);
        let (width, part): (f32, fn(Id) -> Id) = if folded {
            (500.0, |id| id.with("more"))
        } else {
            (900.0, |id| id.with(("chip", 0)))
        };
        let (shapes, picked) = pick_in_menu(width, &mut draw, part, "Compact");
        assert!(has(&shape_texts(&shapes), "Compact"));
        let expected = if enabled {
            vec![SessionBarAction::ChipAction("context")]
        } else {
            Vec::new()
        };
        assert_eq!(picked, expected, "enabled {enabled}, folded {folded}");
    }
}

#[test]
fn a_folded_meter_row_draws_its_fill() {
    let chips = meter_chip(true);
    let mut draw = |ui: &mut Ui| sample_bar(ui, &chips, &[], NAV);
    let (shapes, _) = pick_in_menu(500.0, &mut draw, |id| id.with("more"), "Compact");
    let bars: Vec<Rect> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if (r.rect.height() - 4.0).abs() < 0.01 => Some(r.rect),
            _ => None,
        })
        .collect();
    let track = super::chips::MENU_METER_W;
    let near = |w: f32| bars.iter().find(|r| (r.width() - w).abs() < 0.5);
    let (track_rect, fill) = (near(track), near(track * 0.42));
    assert!(track_rect.is_some() && fill.is_some(), "{bars:?}");
    let (track_rect, fill) = (track_rect.unwrap(), fill.unwrap());
    assert_eq!(fill.left(), track_rect.left());
    let caption = rect_of(&shape_texts(&shapes), "Context: 42%");
    assert!((fill.center().y - caption.center().y).abs() < 4.0);
    assert!(fill.left() > caption.right());
}

/// Draws a card with `status_in_subtitle` set to `flag` and returns its painted texts after a tap on the title.
fn tapped_compact(
    flag: Option<bool>,
    subtitle: Option<&'static str>,
    touch: bool,
) -> Vec<(String, Rect)> {
    let ctx = context();
    let draw = |ui: &mut Ui| {
        let mut bar = SessionBar::<&str>::new("bar", TITLE).status(SessionStatus::Working, None);
        if let Some(subtitle) = subtitle {
            bar = bar.subtitle(subtitle);
        }
        if let Some(on) = flag {
            bar = bar.status_in_subtitle(on);
        }
        let _ = bar.show(ui);
    };
    let finger = Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase: egui::TouchPhase::Cancel,
        pos: Pos2::ZERO,
        force: None,
    };
    let first = if touch { vec![finger] } else { Vec::new() };
    let mut title = Rect::NOTHING;
    for events in [first, Vec::new()] {
        let texts = frame(&ctx, 360.0, events, draw);
        assert!(
            !has(&texts, "Working"),
            "the status label shows before a tap"
        );
        title = rect_of(&texts, TITLE);
    }
    click(&ctx, 360.0, title.center(), draw);
    frame(&ctx, 360.0, Vec::new(), draw)
}

#[test]
fn a_compact_card_can_lead_the_subtitle_with_the_status_label() {
    let line = format!("Working \u{b7} {SUBTITLE}");
    assert!(has(
        &tapped_compact(Some(true), Some(SUBTITLE), false),
        &line
    ));
    assert!(has(&tapped_compact(Some(true), None, false), "Working"));
    assert!(has(&tapped_compact(None, Some(SUBTITLE), true), &line));
    let plain = tapped_compact(None, Some(SUBTITLE), false);
    assert!(has(&plain, SUBTITLE) && !has(&plain, &line));
    let off = tapped_compact(Some(false), Some(SUBTITLE), true);
    assert!(has(&off, SUBTITLE) && !has(&off, &line));

    let ctx = context();
    let mut wide = Vec::new();
    for _ in 0..2 {
        wide = frame(&ctx, 900.0, Vec::new(), |ui| {
            let _ = SessionBar::<&str>::new("bar", TITLE)
                .status(SessionStatus::Working, None)
                .subtitle(SUBTITLE)
                .status_in_subtitle(true)
                .show(ui);
        });
    }
    assert!(has(&wide, "Working") && has(&wide, SUBTITLE) && !has(&wide, &line));
}

#[test]
fn the_more_button_paints_three_dots() {
    let ctx = context();
    let (chips, buttons) = (chips(), buttons());
    let mut target = None;
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes = frame_shapes(&ctx, 500.0, Vec::new(), |ui| {
            target = Some(bar_id(ui).with("more"));
            let _ = sample_bar(ui, &chips, &buttons, NAV);
        });
    }
    let rect = target
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .expect("the more button was drawn");
    let dots = shapes
        .iter()
        .filter(|s| matches!(s, Shape::Circle(c) if rect.contains(c.center)))
        .count();
    assert_eq!(dots, 3);
}

fn tree_rows(child: SessionStatus) -> Vec<SessionRow<'static, u32>> {
    vec![
        SessionRow::new(1, "Plan the release"),
        SessionRow::new(2, "Audit the changelog")
            .depth(1)
            .status(child),
        SessionRow::new(3, "Check the tags").depth(2),
        SessionRow::new(4, "Draft the notes").depth(1),
        SessionRow::new(5, "Port the composer"),
    ]
}

/// Draws `rows` as one section and returns every painted shape.
fn tree_frame(
    ctx: &Context,
    rows: &[SessionRow<'static, u32>],
    query: &mut String,
    events: Vec<Event>,
) -> Vec<Shape> {
    tree_frame_id(ctx, rows, query, events).0
}

/// [`tree_frame`], also returning the list's id.
fn tree_frame_id(
    ctx: &Context,
    rows: &[SessionRow<'static, u32>],
    query: &mut String,
    events: Vec<Event>,
) -> (Vec<Shape>, Id) {
    let sections = [SessionSection {
        title: "Today".into(),
        rows,
        collapsed_by_default: false,
    }];
    let mut id = Id::NULL;
    let shapes = frame_shapes(ctx, 400.0, events, |ui| {
        id = list_id(ui);
        let _ = SessionList::<u32, u8>::new("list", &sections)
            .search(query)
            .child_noun("sub-agent", "sub-agents")
            .show(ui);
    });
    (shapes, id)
}

fn line_count(shapes: &[Shape]) -> usize {
    shapes
        .iter()
        .filter(|s| matches!(s, Shape::LineSegment { .. }))
        .count()
}

#[test]
fn a_folded_parent_shows_its_child_count_and_its_chip_opens_the_tree() {
    let ctx = context();
    let rows = tree_rows(SessionStatus::Idle);
    let mut query = String::new();
    let mut shapes = Vec::new();
    let mut list = Id::NULL;
    for _ in 0..2 {
        (shapes, list) = tree_frame_id(&ctx, &rows, &mut query, Vec::new());
    }
    let texts = shape_texts(&shapes);
    assert!(has(&texts, "Plan the release") && has(&texts, "Port the composer"));
    assert!(!has(&texts, "Audit the changelog"), "children start folded");
    assert!(has(&texts, "2"), "the chip counts direct children");
    let closed_lines = line_count(&shapes);

    let chip = ctx
        .read_response(row_id(list, &1_u32).with("fold"))
        .map(|r| r.rect)
        .expect("the fold chip was drawn");
    for events in [
        vec![
            Event::PointerMoved(chip.center()),
            press(chip.center(), true),
        ],
        vec![press(chip.center(), false)],
    ] {
        tree_frame(&ctx, &rows, &mut query, events);
    }
    let shapes = tree_frame(&ctx, &rows, &mut query, Vec::new());
    let texts = shape_texts(&shapes);
    for title in ["Audit the changelog", "Draft the notes"] {
        assert!(has(&texts, title), "{title:?} missing once open");
        assert!(
            rect_of(&texts, title).left() > rect_of(&texts, "Plan the release").left() + 10.0,
            "{title:?} is indented under its parent"
        );
    }
    assert!(
        !has(&texts, "Check the tags"),
        "a folded child keeps its own children hidden"
    );
    assert!(
        line_count(&shapes) >= closed_lines + 4,
        "connectors are drawn"
    );
}

#[test]
fn a_working_child_opens_its_parent_by_default() {
    let ctx = context();
    let rows = tree_rows(SessionStatus::Working);
    let mut query = String::new();
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes = tree_frame(&ctx, &rows, &mut query, Vec::new());
    }
    let texts = shape_texts(&shapes);
    assert!(has(&texts, "Audit the changelog") && has(&texts, "Draft the notes"));
}

#[test]
fn a_search_hit_on_a_child_keeps_its_ancestors_and_drops_the_rest() {
    let ctx = context();
    let rows = tree_rows(SessionStatus::Idle);
    let mut query = "tags".to_owned();
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes = tree_frame(&ctx, &rows, &mut query, Vec::new());
    }
    let texts = shape_texts(&shapes);
    for title in ["Plan the release", "Audit the changelog", "Check the tags"] {
        assert!(has(&texts, title), "{title:?} missing");
    }
    for title in ["Draft the notes", "Port the composer"] {
        assert!(!has(&texts, title), "{title:?} shown");
    }
}

#[test]
fn the_fold_chip_reads_its_action_and_noun() {
    let fold = Fold {
        count: 1,
        open: false,
        noun: ("sub-agent", "sub-agents"),
    };
    assert_eq!(fold.label(), "Show 1 sub-agent");
    let fold = Fold {
        count: 3,
        open: true,
        ..fold
    };
    assert_eq!(fold.label(), "Hide 3 sub-agents");
    assert!(TreeGuide::default().rails == 0);
}

const CLOSE_TIP: &str = "Close pane";

/// A title card carrying app chrome: drawer button, view menu, switches, a trailing toggle and optional close and drag handle.
struct Chrome {
    views: [ViewItem<'static, u8>; 3],
    leading: Vec<BarButton<'static, &'static str>>,
    trailing: Vec<BarButton<'static, &'static str>>,
    chips: Vec<OptionChip<'static, &'static str>>,
    buttons: Vec<BarButton<'static, &'static str>>,
    close: bool,
    drag: bool,
    one_row: bool,
    max_layout: Option<BarLayout>,
}

impl Chrome {
    fn new() -> Self {
        Self {
            views: views(),
            leading: vec![BarButton::new("drawer", icons::MENU, "Open navigation")],
            trailing: vec![BarButton::new("tools", icons::WRENCH, "Tool calls").selected(true)],
            chips: chips(),
            buttons: buttons(),
            close: false,
            drag: false,
            one_row: false,
            max_layout: None,
        }
    }

    fn show(&self, ui: &mut Ui, salt: &str) -> SessionBarResponse<&'static str, u8> {
        self.bar(salt).show_response(ui)
    }

    /// The card salted `salt`, ready to show.
    fn bar<'s>(&'s self, salt: &str) -> SessionBar<'s, &'static str, u8> {
        let mut bar = SessionBar::new(salt, TITLE)
            .status(SessionStatus::Working, None)
            .subtitle(SUBTITLE)
            .renamable(true)
            .chips(&self.chips)
            .buttons(&self.buttons)
            .nav(NAV)
            .leading(&self.leading)
            .trailing(&self.trailing)
            .detail(DetailLevel::Simple)
            .thinking(true)
            .drag_handle(self.drag)
            .one_row(self.one_row)
            .view(ViewMenu::new(0, &self.views));
        if self.close {
            bar = bar.closable(CLOSE_TIP);
        }
        if let Some(layout) = self.max_layout {
            bar = bar.max_layout(layout);
        }
        bar
    }
}

/// Id of the chrome card salted `salt`.
fn salted(ui: &Ui, salt: &str) -> Id {
    ui.make_persistent_id(IdSalt::new(salt))
}

fn touch_event() -> Event {
    Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase: egui::TouchPhase::Cancel,
        pos: Pos2::ZERO,
        force: None,
    }
}

/// Settles the chrome card `width` wide and returns its painted texts, its id and its last response.
fn settle(
    ctx: &Context,
    chrome: &Chrome,
    width: f32,
    touch: bool,
) -> (
    Vec<(String, Rect)>,
    Id,
    SessionBarResponse<&'static str, u8>,
) {
    let mut out = None;
    let mut texts = Vec::new();
    for pass in 0..3 {
        let events = if touch && pass == 0 {
            vec![touch_event()]
        } else {
            Vec::new()
        };
        texts = frame(ctx, width, events, |ui| {
            let id = salted(ui, "bar");
            out = Some((id, chrome.show(ui, "bar")));
        });
    }
    let (id, response) = out.expect("the frame ran");
    (texts, id, response)
}

fn rect_of_id(ctx: &Context, id: Id) -> Rect {
    ctx.read_response(id)
        .map(|r| r.rect)
        .unwrap_or_else(|| panic!("{id:?} was not drawn"))
}

/// The card's and its chrome's actions in `response`.
fn card_actions(
    response: SessionBarResponse<&'static str, u8>,
) -> Vec<CardAction<&'static str, u8>> {
    let card = response.action.map(CardAction::Card);
    card.into_iter()
        .chain(response.chrome.map(CardAction::Chrome))
        .collect()
}

/// Clicks `p` on the chrome card and returns its actions.
fn click_chrome(
    ctx: &Context,
    chrome: &Chrome,
    width: f32,
    p: Pos2,
) -> Vec<CardAction<&'static str, u8>> {
    let mut actions = Vec::new();
    click(ctx, width, p, |ui| {
        actions.extend(card_actions(chrome.show(ui, "bar")));
    });
    actions
}

/// Opens the chrome card's widget `part`, clicks the row reading `row`; returns the actions.
fn pick_chrome(
    chrome: &Chrome,
    width: f32,
    part: impl Fn(Id) -> Id,
    row: &str,
) -> Vec<CardAction<&'static str, u8>> {
    let ctx = context();
    let (_, id, _) = settle(&ctx, chrome, width, false);
    let trigger = rect_of_id(&ctx, part(id));
    let _ = click_chrome(&ctx, chrome, width, trigger.center());
    let mut texts = Vec::new();
    for _ in 0..2 {
        texts = frame(&ctx, width, Vec::new(), |ui| {
            let _ = chrome.show(ui, "bar");
        });
    }
    click_chrome(&ctx, chrome, width, rect_of(&texts, row).center())
}

#[test]
fn the_row_plan_folds_the_switches_then_the_jump_label_then_the_view_label_then_splits() {
    let w = RowWidths {
        spacing: 2.0,
        gap: 8.0,
        leading: 24.0,
        view: 110.0,
        view_slim: 60.0,
        status: 14.0,
        status_label: 70.0,
        nav: 80.0,
        nav_label: 75.0,
        rule: 9.0,
        buttons: 24.0,
        trailing: 24.0,
        view_group: 220.0,
        more: 24.0,
        close: 24.0,
        more_always: false,
    };
    let room = |plan: &RowPlan, avail: f32| w.title_room(avail, plan);
    let full = RowPlan::defaults(BarLayout::Full);
    assert!(full.view_group && full.buttons && full.nav_label && full.view_label);
    let wide = room(&full, 2000.0);
    assert_eq!(row_plan(BarLayout::Full, 2000.0, &w, 144.0, 144.0), full);

    let at = |extra: f32| 2000.0 - wide + 144.0 + extra;
    let folded = row_plan(BarLayout::Full, at(-1.0), &w, 144.0, 144.0);
    assert!(!folded.view_group && folded.nav_label && folded.view_label && !folded.split);
    assert!(w.shows_more(&folded), "the folded switches open from More");

    let step = |plan: RowPlan| w.title_room(1000.0, &plan);
    let no_switches = RowPlan {
        view_group: false,
        ..full
    };
    let unlabelled = RowPlan {
        nav_label: false,
        ..no_switches
    };
    let slim = RowPlan {
        view_label: false,
        ..unlabelled
    };
    assert!(step(unlabelled) > step(no_switches) && step(slim) > step(unlabelled));
    let short = |plan: RowPlan| 1000.0 - step(plan) + 144.0 - 1.0;
    let plan = row_plan(BarLayout::Full, short(no_switches), &w, 144.0, 144.0);
    assert_eq!(plan, unlabelled);
    let plan = row_plan(BarLayout::Full, short(unlabelled), &w, 144.0, 144.0);
    assert_eq!(plan, slim);
    let split = row_plan(BarLayout::Full, short(slim), &w, 144.0, 144.0);
    assert!(split.split && split.view_label, "{split:?}");
    let tight = row_plan(BarLayout::Compact, 200.0, &w, 144.0, 144.0);
    assert!(tight.split && !tight.view_label, "{tight:?}");

    let elided = RowPlan::defaults(BarLayout::Elided);
    assert!(!elided.view_group && elided.buttons && elided.status_label);
    assert_eq!(
        row_plan(BarLayout::Elided, 2000.0, &w, 144.0, 144.0),
        elided
    );

    let folded = RowPlan::defaults(BarLayout::Folded);
    assert!(!folded.buttons && folded.nav_label && !folded.view_group);
    let room = w.title_room(1000.0, &folded);
    let roomy = row_plan(BarLayout::Folded, 1000.0 - room + 144.0, &w, 144.0, 144.0);
    assert_eq!(
        roomy, folded,
        "the jump keeps its label while the title fits"
    );
    let tight = row_plan(BarLayout::Folded, 1000.0 - room + 143.0, &w, 144.0, 144.0);
    assert!(
        !tight.nav_label && tight.view_label && !tight.split,
        "{tight:?}"
    );

    let compact = RowPlan::defaults(BarLayout::Compact);
    assert!(!compact.status_label && !compact.nav_label && !compact.buttons);
    let room = w.title_room(1000.0, &compact);
    let slim = row_plan(BarLayout::Compact, 1000.0 - room + 143.0, &w, 144.0, 144.0);
    assert!(!slim.view_label && !slim.split, "{slim:?}");
    let slim_room = w.title_room(1000.0, &slim);
    let split = row_plan(
        BarLayout::Compact,
        1000.0 - slim_room + 143.0,
        &w,
        144.0,
        144.0,
    );
    assert!(split.split && split.view_label, "{split:?}");
}

#[test]
fn a_row_kept_to_one_line_folds_the_jump_label_and_keeps_the_view_label_while_the_title_has_room() {
    let w = RowWidths {
        spacing: 2.0,
        gap: 8.0,
        view: 110.0,
        view_slim: 60.0,
        status: 14.0,
        status_label: 70.0,
        nav: 80.0,
        nav_label: 75.0,
        rule: 9.0,
        trailing: 24.0,
        more: 24.0,
        close: 24.0,
        ..RowWidths::default()
    };
    let compact = RowPlan::defaults(BarLayout::Compact);
    let unlabelled = RowPlan {
        nav_label: false,
        ..compact
    };
    let slim = RowPlan {
        view_label: false,
        ..unlabelled
    };
    let at = |plan: &RowPlan, title: f32| 1000.0 - w.title_room(1000.0, plan) + title;
    // A title of 100 points with the label: short of the 144-point fold aim, past the 72-point split.
    let avail = at(&unlabelled, 100.0);
    let plan = row_plan(BarLayout::Compact, avail, &w, 144.0, 72.0);
    assert_eq!(
        plan, unlabelled,
        "the view label went while the title kept room"
    );
    assert_eq!(
        row_plan(BarLayout::Compact, avail, &w, 144.0, 144.0),
        slim,
        "a plain card drops the view label to centre its title"
    );
    let plan = row_plan(BarLayout::Compact, at(&unlabelled, 71.0), &w, 144.0, 72.0);
    assert_eq!(
        plan, slim,
        "the view label stayed with no room for the title"
    );
    let plan = row_plan(BarLayout::Compact, at(&slim, 71.0), &w, 144.0, 72.0);
    assert!(plan.split, "{plan:?}");
}

#[test]
fn held_digits_widen_every_digit_and_pad_lone_ones() {
    use super::title_card::held_digits;
    assert_eq!(held_digits("Running 9s", '4'), "Running 44s");
    assert_eq!(held_digits("Running 4m05s", '8'), "Running 88m88s");
    assert_eq!(held_digits("Running 1m 05s", '4'), "Running 44m 44s");
    assert_eq!(held_digits("2 left of 120", '7'), "77 left of 777");
    assert_eq!(held_digits("Idle", '4'), "Idle");
}

#[test]
fn the_row_plan_reads_the_reserved_status_width_so_a_ticking_label_keeps_it() {
    let ctx = context();
    let views = views();
    let leading = [BarButton::new("drawer", icons::MENU, "Open navigation")];
    let ticks: [&[&'static str]; 4] = [
        &[
            "Running 0s",
            "Running 9s",
            "Running 10s",
            "Running 44s",
            "Running 59s",
        ],
        &[
            "Running 1m00s",
            "Running 4m41s",
            "Running 4m44s",
            "Running 4m45s",
            "Running 9m59s",
            "Running 10m00s",
            "Running 59m59s",
        ],
        &["Running 1h00m", "Running 9h59m", "Running 10h00m"],
        &["Running 1m 11s", "Running 1m 58s", "Running 9m 00s"],
    ];
    let mut checked = 0;
    frame(&ctx, 400.0, Vec::new(), |ui| {
        let small = TextStyle::Small.resolve(ui.style());
        let width = |text: &str| text_galley(ui, text, small.clone()).size().x;
        assert!(
            width("Running 4m44s") > width("Running 0m00s"),
            "the font's 4 is wider than its 0, so a zero reserve would let a tick flip the row"
        );
        assert!(width("Running 10s") > width("Running 9s"));
        let widths = |label: &'static str, layout| {
            SessionBar::<&str>::new("bar", TITLE)
                .status(SessionStatus::Working, Some(label.into()))
                .nav(NAV)
                .leading(&leading)
                .view(ViewMenu::new(0, &views))
                .row_widths(ui, layout)
        };
        for group in ticks {
            for label in group {
                assert!(super::title_card::reserved_width(ui, label) >= width(label));
            }
            for layout in [
                BarLayout::Full,
                BarLayout::Elided,
                BarLayout::Folded,
                BarLayout::Compact,
            ] {
                let first = widths(group[0], layout);
                for label in &group[1..] {
                    assert_eq!(widths(label, layout), first, "{label:?} at {layout:?}");
                    checked += 1;
                }
            }
        }
    });
    assert_eq!(checked, 4 * (4 + 6 + 2 + 2), "the frame ran");
}

#[test]
fn a_card_holds_the_widest_label_of_each_status_until_the_session_changes() {
    let views = views();
    let leading = [BarButton::new("drawer", icons::MENU, "Open navigation")];
    let title = "Fix the scroll jump in the transcript ".repeat(8);
    let title_w = |ctx: &Context, status: SessionStatus, label: &'static str, session: u32| {
        let mut id = Id::NULL;
        for _ in 0..2 {
            frame(ctx, 900.0, Vec::new(), |ui| {
                id = bar_id(ui);
                let _ = SessionBar::<&str>::new("bar", title.as_str())
                    .status(status, Some(label.into()))
                    .session(session)
                    .leading(&leading)
                    .view(ViewMenu::new(0, &views))
                    .show_response(ui);
            });
        }
        rect_of_id(ctx, id.with("title")).width()
    };
    let (working, waiting) = (SessionStatus::Working, SessionStatus::Waiting);
    let long_label = "Compacting the context window";
    let ctx = context();
    let long = title_w(&ctx, working, long_label, 1);
    let fresh = title_w(&context(), working, "Running 5s", 1);
    assert!(
        fresh > long + 40.0,
        "{fresh} vs {long}: the status reserve sets the title's room"
    );
    assert_eq!(
        title_w(&ctx, working, "Running 5s", 1),
        long,
        "a shorter label in the same status keeps the reserve"
    );
    assert_eq!(
        title_w(&ctx, waiting, "Running 5s", 1),
        title_w(&context(), waiting, "Running 5s", 1),
        "another status keeps its own reserve"
    );
    assert_eq!(
        title_w(&ctx, working, "Running 5s", 1),
        long,
        "returning to the status brings its reserve back"
    );
    assert_eq!(
        title_w(&ctx, working, "Running 5s", 2),
        fresh,
        "another session drops it"
    );
}

#[test]
fn a_wide_chrome_card_shows_its_switches_inline_and_reports_them() {
    let chrome = Chrome::new();
    let ctx = context();
    let (texts, id, _) = settle(&ctx, &chrome, 900.0, false);
    for text in [
        "Chats",
        "Simple",
        "Detailed",
        "Thinking",
        "Your messages",
        TITLE,
        "gpt-5",
    ] {
        assert!(has(&texts, text), "{text:?} missing");
    }
    let view = rect_of_id(&ctx, id.with("view"));
    let title = rect_of(&texts, TITLE);
    assert!(view.right() < title.left() && (view.center().y - title.center().y).abs() < 3.0);
    let thinking = click_chrome(&ctx, &chrome, 900.0, rect_of(&texts, "Thinking").center());
    assert_eq!(thinking, vec![ChromeAction::Thinking(false).into()]);
    let detail = click_chrome(&ctx, &chrome, 900.0, rect_of(&texts, "Detailed").center());
    assert_eq!(
        detail,
        vec![ChromeAction::Detail(DetailLevel::Detailed).into()]
    );
    let picked = pick_chrome(&chrome, 900.0, |id| id.with("view"), "Inbox");
    assert_eq!(picked, vec![ChromeAction::View(1).into()]);
    let tools = pick_trailing(&chrome, 900.0);
    assert_eq!(tools, vec![SessionBarAction::Button("tools").into()]);
}

/// Clicks the first trailing button of the chrome card `width` wide.
fn pick_trailing(chrome: &Chrome, width: f32) -> Vec<CardAction<&'static str, u8>> {
    let ctx = context();
    let (_, id, _) = settle(&ctx, chrome, width, false);
    let rect = rect_of_id(&ctx, id.with(("trail", 0)));
    click_chrome(&ctx, chrome, width, rect.center())
}

#[test]
fn a_narrow_chrome_card_folds_its_switches_into_more() {
    let chrome = Chrome::new();
    let ctx = context();
    let (texts, id, response) = settle(&ctx, &chrome, 500.0, false);
    for text in ["Simple", "Detailed", "Thinking", "gpt-5"] {
        assert!(!has(&texts, text), "{text:?} shown inline when narrow");
    }
    assert!(has(&texts, "Chats") || ctx.read_response(id.with("view")).is_some());
    let tools = rect_of_id(&ctx, id.with(("trail", 0)));
    assert!(
        response.rect.contains_rect(tools),
        "the trailing toggle stays inline"
    );
    assert_eq!(
        pick_chrome(&chrome, 500.0, |id| id.with("more"), "Detailed"),
        vec![ChromeAction::Detail(DetailLevel::Detailed).into()]
    );
    assert_eq!(
        pick_chrome(&chrome, 500.0, |id| id.with("more"), "Thinking"),
        vec![ChromeAction::Thinking(false).into()]
    );
    assert_eq!(
        pick_chrome(&chrome, 500.0, |id| id.with("more"), "Files (2)"),
        vec![SessionBarAction::Button("files").into()]
    );
    assert_eq!(
        pick_trailing(&chrome, 500.0),
        vec![SessionBarAction::Button("tools").into()]
    );
}

#[test]
fn the_trailing_buttons_and_close_never_fold() {
    let chrome = Chrome {
        close: true,
        ..Chrome::new()
    };
    let ctx = context();
    for width in (300..=1000).step_by(50) {
        let width = width as f32;
        let (_, id, response) = settle(&ctx, &chrome, width, false);
        for part in [
            id.with(("trail", 0)),
            id.with("close"),
            id.with(("lead", 0)),
        ] {
            let rect = rect_of_id(&ctx, part);
            assert!(
                response.rect.contains_rect(rect) && rect.right() <= width,
                "{part:?} at {width}: {rect:?} outside {:?}",
                response.rect
            );
        }
    }
}

#[test]
fn a_narrow_touch_card_moves_its_chrome_above_the_title() {
    let chrome = Chrome::new();
    let ctx = context();
    let (texts, id, response) = settle(&ctx, &chrome, 360.0, true);
    let title = rect_of(&texts, TITLE);
    for part in [
        id.with("view"),
        id.with("more"),
        id.with(("lead", 0)),
        id.with(("trail", 0)),
    ] {
        let rect = rect_of_id(&ctx, part);
        assert!(
            rect.bottom() <= title.top(),
            "{part:?} {rect:?} is not above {title:?}"
        );
    }
    let next = rect_of_id(&ctx, id.with("nav_next"));
    assert!(
        next.y_range().contains(title.center().y),
        "the jump stays on the title row"
    );
    assert!(has(&texts, "Chats"), "the view menu shows its label again");
    assert!(response.rect.width() <= 360.0);
}

#[test]
fn a_crowded_row_slims_the_view_menu_and_keeps_its_name() {
    let mut chrome = Chrome::new();
    chrome.trailing = ["a", "b", "c", "d"]
        .map(|k| BarButton::new(k, icons::FILE, k))
        .to_vec();
    let ctx = context();
    ctx.enable_accesskit();
    let (texts, id, _) = settle(&ctx, &chrome, 400.0, true);
    assert!(!has(&texts, "Chats"), "the slim view menu paints no label");
    let view = rect_of_id(&ctx, id.with("view"));
    let full = {
        let mut w = 0.0;
        frame(&ctx, 400.0, Vec::new(), |ui| {
            w = ViewMenu::new(0, &chrome.views).width(ui, false);
            let _ = chrome.show(ui, "bar");
        });
        w
    };
    assert!(view.width() < full, "{view:?} vs {full}");
    let mut output = ctx.run_ui(input(400.0, Vec::new()), |ui| {
        CentralPanel::default().show(ui, |ui| {
            let _ = chrome.show(ui, "bar");
        });
    });
    output.textures_delta.clear();
    let update = output
        .platform_output
        .accesskit_update
        .expect("accesskit is on");
    assert!(
        update
            .nodes
            .iter()
            .any(|(_, n)| n.role() == egui::accesskit::Role::ComboBox && n.label() == Some("Chats")),
        "the slim trigger keeps its name"
    );
}

#[test]
fn the_close_button_reports_close() {
    let chrome = Chrome {
        close: true,
        ..Chrome::new()
    };
    let ctx = context();
    let (_, id, _) = settle(&ctx, &chrome, 900.0, false);
    let close = rect_of_id(&ctx, id.with("close"));
    assert_eq!(
        click_chrome(&ctx, &chrome, 900.0, close.center()),
        vec![ChromeAction::Close.into()]
    );
}

#[test]
fn the_card_and_list_actions_keep_their_variants_and_report_the_rest_beside_them() {
    // Matches every variant without a wildcard.
    fn card(action: &SessionBarAction<&str>) -> u8 {
        match action {
            SessionBarAction::Rename(_) => 0,
            SessionBarAction::Chip { .. } => 1,
            SessionBarAction::ChipAction(_) => 2,
            SessionBarAction::ChipToggle { .. } => 3,
            SessionBarAction::Button(_) => 4,
            SessionBarAction::Nav(_) => 5,
            SessionBarAction::DismissError => 6,
        }
    }
    // Matches every variant without a wildcard.
    fn list(action: &SessionListAction<u32, u8>) -> u8 {
        match action {
            SessionListAction::Open(_) => 0,
            SessionListAction::Menu { .. } => 1,
            SessionListAction::MentionInChat(_) => 2,
        }
    }
    let chrome = Chrome {
        close: true,
        ..Chrome::new()
    };
    let ctx = context();
    let (texts, id, _) = settle(&ctx, &chrome, 900.0, false);
    let close = rect_of_id(&ctx, id.with("close"));
    let mut shown = Vec::new();
    let mut responses = Vec::new();
    for (p, plain) in [(close.center(), true), (close.center(), false)] {
        click(&ctx, 900.0, p, |ui| {
            if plain {
                shown.extend(chrome.bar("bar").show(ui));
            } else {
                responses.push(chrome.show(ui, "bar"));
            }
        });
    }
    assert!(shown.is_empty(), "show returned a chrome action: {shown:?}");
    let closed: Vec<_> = responses.iter().filter_map(|r| r.chrome.clone()).collect();
    assert_eq!(closed, vec![ChromeAction::Close]);
    assert!(responses.iter().all(|r| r.action.is_none()));
    let tools = pick_trailing(&chrome, 900.0);
    let codes: Vec<u8> = tools
        .iter()
        .filter_map(|a| match a {
            CardAction::Card(a) => Some(card(a)),
            CardAction::Chrome(_) => None,
        })
        .collect();
    assert_eq!(codes, vec![4], "{texts:?}");

    let drag = drag_row(true, 5, &[vec2(30.0, 10.0), vec2(60.0, 20.0)]);
    assert_eq!(drag.actions, vec![Listed::Drag(5)]);
    let ctx = context();
    let rows = drag_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let opened = std::cell::RefCell::new(Vec::new());
    let target = std::cell::Cell::new(None);
    let draw = |ui: &mut Ui| {
        target.set(Some(row_id(list_id(ui), &5_u32)));
        let action = SessionList::<u32, u8>::new("list", &sections)
            .draggable(true)
            .show(ui);
        opened.borrow_mut().extend(action.map(|a| list(&a)));
    };
    frame(&ctx, 400.0, Vec::new(), draw);
    frame(&ctx, 400.0, Vec::new(), draw);
    let row = rect_of_id(&ctx, target.get().expect("the frame ran"));
    click(&ctx, 400.0, row.center(), draw);
    assert_eq!(*opened.borrow(), vec![0], "a click opens through show");
}

#[test]
fn a_card_kept_to_a_layout_lays_out_as_that_layout_at_any_width() {
    let m = metrics::Metrics::for_density(Density::Regular);
    let one_h = m.control_h + 2.0 * m.gap.y;
    let card = |max_layout| Chrome {
        max_layout,
        ..Chrome::new()
    };
    let (texts, _, wide) = settle(&context(), &card(None), 900.0, false);
    assert!(
        has(&texts, SUBTITLE) && has(&texts, "gpt-5") && wide.rect.height() > one_h + 1.0,
        "{texts:?}"
    );
    let (texts, _, compact) = settle(&context(), &card(Some(BarLayout::Compact)), 900.0, false);
    assert!(
        !has(&texts, SUBTITLE) && !has(&texts, "gpt-5") && has(&texts, TITLE),
        "{texts:?}"
    );
    assert!(
        (compact.rect.height() - one_h).abs() < 0.5,
        "a compact card is {} tall",
        compact.rect.height()
    );
    let (texts, _, folded) = settle(&context(), &card(Some(BarLayout::Folded)), 900.0, false);
    assert!(has(&texts, SUBTITLE) && !has(&texts, "gpt-5"), "{texts:?}");
    assert!(folded.rect.height() < wide.rect.height() - 1.0);
    let narrow = settle(&context(), &card(None), 400.0, false).0;
    let loose = settle(&context(), &card(Some(BarLayout::Full)), 400.0, false).0;
    assert_eq!(
        loose, narrow,
        "a cap fuller than the width's layout changed the card"
    );
}

#[test]
fn the_measured_groups_match_the_drawn_ones() {
    let chrome = Chrome {
        close: true,
        ..Chrome::new()
    };
    let ctx = context();
    let (_, id, response) = settle(&ctx, &chrome, 1100.0, false);
    let mut widths = None;
    frame(&ctx, 1100.0, Vec::new(), |ui| {
        let bar = SessionBar::new("bar", TITLE)
            .status(SessionStatus::Working, None)
            .chips(&chrome.chips)
            .buttons(&chrome.buttons)
            .nav(NAV)
            .leading(&chrome.leading)
            .trailing(&chrome.trailing)
            .detail(DetailLevel::Simple)
            .thinking(true)
            .closable(CLOSE_TIP)
            .view(ViewMenu::new(0, &chrome.views));
        widths = Some(bar.row_widths(ui, BarLayout::Full));
        let _ = chrome.show(ui, "bar");
    });
    let widths = widths.expect("the frame ran");
    let plan = RowPlan::defaults(BarLayout::Full);
    let pad = metrics::Metrics::for_density(Density::Regular).pad.x;
    let row_right = response.rect.right() - pad;
    let row_left = response.rect.left() + pad;
    let switch = rect_of_id(&ctx, id.with("detail"));
    let close = rect_of_id(&ctx, id.with("close"));
    assert!(
        (close.right() - row_right).abs() < 0.5,
        "{close:?} {row_right}"
    );
    assert!(
        ((row_right - switch.left()) - widths.right_w(&plan)).abs() < 0.5,
        "drawn {} measured {}",
        row_right - switch.left(),
        widths.right_w(&plan)
    );
    let view = rect_of_id(&ctx, id.with("view"));
    assert!(
        ((view.right() - row_left) - widths.lead_w(&plan)).abs() < 0.5,
        "drawn {} measured {}",
        view.right() - row_left,
        widths.lead_w(&plan)
    );
}

/// Presses at `from`, moves by each of `steps` in turn, then releases; returns the chrome card's responses.
fn drag_chrome(
    ctx: &Context,
    chrome: &Chrome,
    from: Pos2,
    steps: &[egui::Vec2],
) -> Vec<SessionBarResponse<&'static str, u8>> {
    let mut out = Vec::new();
    let mut run = |events: Vec<Event>| {
        frame(ctx, 900.0, events, |ui| out.push(chrome.show(ui, "bar")));
    };
    run(vec![Event::PointerMoved(from), press(from, true)]);
    for step in steps {
        run(vec![Event::PointerMoved(from + *step)]);
    }
    let last = from + steps.last().copied().unwrap_or_default();
    run(vec![press(last, false)]);
    run(Vec::new());
    out
}

/// A point on the chrome card's background clear of every control: the left end of the subtitle row.
fn bare_point(texts: &[(String, Rect)], card: Rect) -> Pos2 {
    Pos2::new(card.left() + 4.0, rect_of(texts, SUBTITLE).center().y)
}

#[test]
fn dragging_the_background_reports_one_drag_start() {
    let chrome = Chrome {
        drag: true,
        ..Chrome::new()
    };
    let ctx = context();
    let (texts, _, settled) = settle(&ctx, &chrome, 900.0, false);
    let bare = bare_point(&texts, settled.rect);
    let steps = [
        vec2(3.0, 0.0),
        vec2(20.0, 2.0),
        vec2(40.0, 4.0),
        vec2(60.0, 4.0),
    ];
    let out = drag_chrome(&ctx, &chrome, bare, &steps);
    assert_eq!(out.iter().filter(|r| r.drag_started).count(), 1, "{out:?}");
    assert!(out.iter().all(|r| r.action.is_none() && !r.clicked));
}

#[test]
fn a_press_on_a_control_never_drags_the_card() {
    let chrome = Chrome {
        drag: true,
        ..Chrome::new()
    };
    let ctx = context();
    let (_, id, _) = settle(&ctx, &chrome, 900.0, false);
    let button = rect_of_id(&ctx, id.with(("button", 0)));
    let steps = [vec2(20.0, 0.0), vec2(40.0, 0.0)];
    let out = drag_chrome(&ctx, &chrome, button.center(), &steps);
    assert!(
        out.iter().all(|r| !r.drag_started && r.action.is_none()),
        "{out:?}"
    );
    let title = settle(&ctx, &chrome, 900.0, false).0;
    let out = drag_chrome(&ctx, &chrome, rect_of(&title, TITLE).center(), &steps);
    assert_eq!(
        out.iter().filter(|r| r.drag_started).count(),
        1,
        "the title drags the card"
    );
}

#[test]
fn a_still_click_on_the_background_clicks_and_a_long_hold_does_not_drag() {
    let chrome = Chrome {
        drag: true,
        ..Chrome::new()
    };
    let ctx = context();
    let (texts, _, settled) = settle(&ctx, &chrome, 900.0, false);
    let bare = bare_point(&texts, settled.rect);
    let mut out = Vec::new();
    click(&ctx, 900.0, bare, |ui| out.push(chrome.show(ui, "bar")));
    assert!(out.iter().any(|r| r.clicked), "{out:?}");
    assert!(out.iter().all(|r| !r.drag_started && r.action.is_none()));

    let mut held = Vec::new();
    for (t, events) in [
        (10.0, vec![Event::PointerMoved(bare), press(bare, true)]),
        (10.5, Vec::new()),
        (11.2, Vec::new()),
        (11.6, vec![press(bare, false)]),
    ] {
        let raw = RawInput {
            time: Some(t),
            ..input(900.0, events)
        };
        ctx.run_ui(raw, |ui| {
            CentralPanel::default().show(ui, |ui| held.push(chrome.show(ui, "bar")));
        })
        .drop_without_applying_deltas();
    }
    assert!(
        held.iter().all(|r| !r.drag_started && !r.clicked),
        "{held:?}"
    );
}

#[test]
fn a_press_just_beside_a_button_reaches_it_with_or_without_the_drag_handle() {
    for drag in [false, true] {
        let chrome = Chrome {
            drag,
            ..Chrome::new()
        };
        let ctx = context();
        let (_, id, settled) = settle(&ctx, &chrome, 900.0, false);
        let tools = rect_of_id(&ctx, id.with(("trail", 0)));
        let near = tools.center_top() - vec2(0.0, 2.0);
        assert!(settled.rect.contains(near), "{near:?} is on the card");
        let mut out = Vec::new();
        click(&ctx, 900.0, near, |ui| out.push(chrome.show(ui, "bar")));
        let actions: Vec<_> = out.iter().filter_map(|r| r.action.clone()).collect();
        assert_eq!(
            actions,
            vec![SessionBarAction::Button("tools")],
            "drag handle {drag}"
        );
        assert!(out.iter().all(|r| !r.clicked && !r.drag_started), "{out:?}");
    }
}

#[test]
fn two_cards_in_one_frame_keep_their_own_state() {
    let a = Chrome {
        drag: true,
        ..Chrome::new()
    };
    let b = Chrome {
        close: true,
        ..Chrome::new()
    };
    let ctx = context();
    let actions = std::cell::RefCell::new(Vec::new());
    let ids = std::cell::Cell::new((Id::NULL, Id::NULL));
    let draw = |ui: &mut Ui, start: bool, salts: (&str, &str)| {
        ui.vertical(|ui| {
            let (ida, idb) = (salted(ui, salts.0), salted(ui, salts.1));
            ids.set((ida, idb));
            if start {
                start_rename(ui, ida, TITLE, owner_of(None, TITLE));
            }
            let mut actions = actions.borrow_mut();
            actions.extend(a.show(ui, salts.0).action.map(|x| ('a', x)));
            actions.extend(b.show(ui, salts.1).action.map(|x| ('b', x)));
        });
    };
    let pair = ("pane_a", "pane_b");
    let width = 500.0;
    frame(&ctx, width, Vec::new(), |ui| draw(ui, true, pair));
    let texts = frame(&ctx, width, Vec::new(), |ui| draw(ui, false, pair));
    assert!(
        !texts.iter().any(|(t, _)| t.contains(" use of ")),
        "distinct salts share no id: {texts:?}"
    );
    assert!(has(&texts, TITLE), "the other card keeps its title");
    frame(&ctx, width, vec![Event::Text("Renamed".into())], |ui| {
        draw(ui, false, pair)
    });
    frame(&ctx, width, Vec::new(), |ui| draw(ui, false, pair));
    frame(&ctx, width, vec![key(Key::Enter)], |ui| {
        draw(ui, false, pair)
    });
    frame(&ctx, width, Vec::new(), |ui| draw(ui, false, pair));
    assert!(
        matches!(actions.borrow().as_slice(), [('a', SessionBarAction::Rename(name))] if name.contains("Renamed")),
        "{:?}",
        actions.borrow()
    );
    let (ida, idb) = ids.get();
    let more_b = rect_of_id(&ctx, idb.with("more"));
    assert!(more_b.top() > rect_of_id(&ctx, ida.with("more")).bottom());
    let popup = |id: Id| egui::Popup::is_id_open(&ctx, id.with("more").with("egui_theme_kit.menu"));
    click(&ctx, width, more_b.center(), |ui| draw(ui, false, pair));
    frame(&ctx, width, Vec::new(), |ui| draw(ui, false, pair));
    assert!(
        popup(idb) && !popup(ida),
        "only the clicked card's menu opens"
    );

    let same = frame(&ctx, width, Vec::new(), |ui| {
        draw(ui, false, ("same", "same"))
    });
    let clashes = frame(&ctx, width, Vec::new(), |ui| {
        draw(ui, false, ("same", "same"))
    });
    assert!(
        same.iter()
            .chain(&clashes)
            .any(|(t, _)| t.contains(" use of ")),
        "one salt for two cards clashes, so the check above can fail"
    );
}

fn drag_rows() -> Vec<SessionRow<'static, u32>> {
    tree_rows(SessionStatus::Working)
}

/// What a sample list reported in one frame: its action, or the key of a row whose drag began.
#[derive(Debug, PartialEq)]
enum Listed {
    Action(SessionListAction<u32, u8>),
    Drag(u32),
}

/// The action and the started drag of `response`, in that order.
fn listed(response: SessionListResponse<u32, u8>) -> Vec<Listed> {
    let action = response.action.map(Listed::Action);
    action
        .into_iter()
        .chain(response.dragged.map(Listed::Drag))
        .collect()
}

/// Draws the draggable sample list with `open` rows; returns what it reported.
fn drag_list(
    ui: &mut Ui,
    sections: &[SessionSection<'_, u32>],
    open: &[u32],
    draggable: bool,
) -> Vec<Listed> {
    let menu = [MenuEntry {
        id: 1_u8,
        label: "Open to the side".into(),
        icon: None,
        danger: false,
    }];
    let list = SessionList::new("list", sections)
        .child_noun("sub-agent", "sub-agents")
        .row_menu(&menu)
        .open_keys(open)
        .draggable(draggable);
    listed(list.show_response(ui))
}

/// What dragging a sample row produced.
struct RowDrag {
    actions: Vec<Listed>,
    /// Texts painted on the last frame before the release.
    mid: Vec<(String, Rect)>,
    /// The key the drag payload carried after each frame.
    payloads: Vec<Option<u32>>,
}

/// Presses on the row keyed `key`, moves by each of `steps`, then releases.
fn drag_row(draggable: bool, key: u32, steps: &[egui::Vec2]) -> RowDrag {
    let ctx = context();
    let rows = drag_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let mut actions = Vec::new();
    let mut target = None;
    for _ in 0..2 {
        frame(&ctx, 400.0, Vec::new(), |ui| {
            target = Some(row_id(list_id(ui), &key));
            actions.extend(drag_list(ui, &sections, &[], draggable));
        });
    }
    actions.clear();
    let from = rect_of_id(&ctx, target.expect("the frame ran")).center();
    let mut payloads = Vec::new();
    let mut mid = Vec::new();
    let mut run = |events: Vec<Event>, actions: &mut Vec<_>| {
        let texts = frame(&ctx, 400.0, events, |ui| {
            actions.extend(drag_list(ui, &sections, &[], draggable));
        });
        payloads.push(DragAndDrop::payload::<SessionDrag<u32>>(&ctx).map(|p| p.0));
        texts
    };
    run(
        vec![Event::PointerMoved(from), press(from, true)],
        &mut actions,
    );
    for step in steps {
        mid = run(vec![Event::PointerMoved(from + *step)], &mut actions);
    }
    let last = from + steps.last().copied().unwrap_or_default();
    run(vec![press(last, false)], &mut actions);
    run(Vec::new(), &mut actions);
    RowDrag {
        actions,
        mid,
        payloads,
    }
}

#[test]
fn a_draggable_row_reports_one_drag_and_carries_its_key() {
    let steps = [vec2(2.0, 0.0), vec2(30.0, 10.0), vec2(60.0, 20.0)];
    let RowDrag {
        actions,
        mid,
        payloads,
    } = drag_row(true, 5, &steps);
    assert_eq!(actions, vec![Listed::Drag(5)]);
    assert_eq!(
        payloads.iter().filter(|p| **p == Some(5)).count(),
        2,
        "{payloads:?}"
    );
    assert_eq!(
        payloads.last(),
        Some(&None),
        "the payload ends with the release"
    );
    let titles = mid.iter().filter(|(t, _)| t == "Port the composer").count();
    assert_eq!(titles, 2, "the row and its pill at the pointer");

    let still = drag_row(false, 5, &steps);
    assert!(
        still.actions.is_empty() && still.payloads.iter().all(Option::is_none),
        "{:?}",
        still.actions
    );
}

#[test]
fn a_draggable_row_still_opens_on_a_click_and_keeps_its_menu() {
    let ctx = context();
    let rows = drag_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let actions = std::cell::RefCell::new(Vec::new());
    let target = std::cell::Cell::new(None);
    let draw = |ui: &mut Ui| {
        target.set(Some(row_id(list_id(ui), &5_u32)));
        actions
            .borrow_mut()
            .extend(drag_list(ui, &sections, &[], true));
    };
    frame(&ctx, 400.0, Vec::new(), draw);
    frame(&ctx, 400.0, Vec::new(), draw);
    let rect = rect_of_id(&ctx, target.get().expect("the frame ran"));
    click(&ctx, 400.0, rect.center(), draw);
    assert_eq!(
        *actions.borrow(),
        vec![Listed::Action(SessionListAction::Open(5))]
    );
    actions.borrow_mut().clear();
    let p = rect.center();
    let secondary = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(
        &ctx,
        400.0,
        vec![Event::PointerMoved(p), secondary(true)],
        draw,
    );
    frame(&ctx, 400.0, vec![secondary(false)], draw);
    let texts = frame(&ctx, 400.0, Vec::new(), draw);
    click(
        &ctx,
        400.0,
        rect_of(&texts, "Open to the side").center(),
        draw,
    );
    assert_eq!(
        *actions.borrow(),
        vec![Listed::Action(SessionListAction::Menu { key: 5, item: 1 })]
    );
}

#[test]
fn a_press_on_a_fold_chip_never_drags_its_row() {
    let ctx = context();
    let rows = tree_rows(SessionStatus::Idle);
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let mut actions = Vec::new();
    let mut list = Id::NULL;
    for _ in 0..2 {
        frame(&ctx, 400.0, Vec::new(), |ui| {
            list = list_id(ui);
            actions.extend(drag_list(ui, &sections, &[], true));
        });
    }
    let chip = rect_of_id(&ctx, row_id(list, &1_u32).with("fold")).center();
    for events in [
        vec![Event::PointerMoved(chip), press(chip, true)],
        vec![Event::PointerMoved(chip + vec2(30.0, 0.0))],
        vec![Event::PointerMoved(chip + vec2(60.0, 0.0))],
        vec![press(chip + vec2(60.0, 0.0), false)],
    ] {
        frame(&ctx, 400.0, events, |ui| {
            actions.extend(drag_list(ui, &sections, &[], true));
        });
    }
    assert!(actions.is_empty(), "{actions:?}");
}

/// Rects of accent bars a list paints: three points wide.
fn accent_bars(shapes: &[Shape]) -> Vec<Rect> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if (r.rect.width() - 3.0).abs() < 0.01 => Some(r.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn rows_open_elsewhere_get_a_faint_bar_and_unfold_their_parents() {
    let ctx = context();
    ctx.enable_accesskit();
    let rows = tree_rows(SessionStatus::Idle);
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let sections = &sections;
    let draw = |open: &'static [u32]| {
        move |ui: &mut Ui| {
            let _ = drag_list(ui, sections, open, false);
        }
    };
    let mut plain = Vec::new();
    for _ in 0..2 {
        plain = frame_shapes(&ctx, 400.0, Vec::new(), draw(&[]));
    }
    assert!(!has(&shape_texts(&plain), "Check the tags"));
    assert!(accent_bars(&plain).is_empty());

    let ctx = context();
    ctx.enable_accesskit();
    let mut marked = Vec::new();
    for _ in 0..2 {
        marked = frame_shapes(&ctx, 400.0, Vec::new(), draw(&[3, 5]));
    }
    let texts = shape_texts(&marked);
    for title in ["Plan the release", "Audit the changelog", "Check the tags"] {
        assert!(
            has(&texts, title),
            "{title:?} hidden: an open row unfolds its parents"
        );
    }
    let bars = accent_bars(&marked);
    assert_eq!(bars.len(), 2, "{bars:?}");
    for title in ["Check the tags", "Port the composer"] {
        let row = rect_of(&texts, title);
        assert!(
            bars.iter().any(|b| b.y_range().contains(row.center().y)),
            "{title:?} has no bar"
        );
    }
    let mut output = ctx.run_ui(input(400.0, Vec::new()), |ui| {
        CentralPanel::default().show(ui, draw(&[3, 5]));
    });
    output.textures_delta.clear();
    let update = output
        .platform_output
        .accesskit_update
        .expect("accesskit is on");
    let described: Vec<&str> = update
        .nodes
        .iter()
        .filter(|(_, n)| n.description() == Some("Open in a pane"))
        .filter_map(|(_, n)| n.label())
        .collect();
    assert_eq!(described.len(), 2, "{described:?}");
    assert!(described.contains(&"Check the tags") && described.contains(&"Port the composer"));
}

#[test]
fn a_long_press_on_a_draggable_row_opens_its_menu_and_drags_nothing() {
    let ctx = context();
    let rows = drag_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let actions = std::cell::RefCell::new(Vec::new());
    let target = std::cell::Cell::new(None);
    let draw = |ui: &mut Ui| {
        target.set(Some(row_id(list_id(ui), &5_u32)));
        actions
            .borrow_mut()
            .extend(drag_list(ui, &sections, &[], true));
    };
    frame(&ctx, 400.0, vec![touch_event()], draw);
    frame(&ctx, 400.0, Vec::new(), draw);
    let p = rect_of_id(&ctx, target.get().expect("the frame ran")).center();
    let finger = |phase| Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(7),
        phase,
        pos: p,
        force: None,
    };
    let mut seen = Vec::new();
    for (t, events) in [
        (
            20.0,
            vec![
                finger(egui::TouchPhase::Start),
                Event::PointerMoved(p),
                press(p, true),
            ],
        ),
        (20.4, Vec::new()),
        (21.0, Vec::new()),
        (21.2, vec![finger(egui::TouchPhase::End), press(p, false)]),
        (21.3, vec![Event::PointerGone]),
        (21.4, Vec::new()),
    ] {
        let raw = RawInput {
            time: Some(t),
            ..input(400.0, events)
        };
        let mut out = ctx.run_ui(raw, |ui| {
            CentralPanel::default().show(ui, draw);
        });
        out.textures_delta.clear();
        seen.push(
            out.shapes.iter().any(
                |s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "Open to the side"),
            ),
        );
    }
    assert_eq!(
        seen,
        [false, false, false, true, true, true],
        "the menu opens after the press is held"
    );
    assert!(actions.borrow().is_empty(), "{:?}", actions.borrow());
    assert!(DragAndDrop::payload::<SessionDrag<u32>>(&ctx).is_none());
}

#[test]
fn a_draggable_list_still_scrolls_by_wheel() {
    let ctx = context();
    let rows: Vec<SessionRow<'static, u32>> = (0..24)
        .map(|i| SessionRow::new(i, format!("Session {i}")))
        .collect();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let mut actions = Vec::new();
    let mut run = |events: Vec<Event>| {
        let mut seen = (0.0, Rect::NOTHING);
        frame(&ctx, 400.0, events, |ui| {
            let out = egui::ScrollArea::vertical()
                .id_salt("rows")
                .max_height(200.0)
                .show(ui, |ui| drag_list(ui, &sections, &[], true));
            actions.extend(out.inner);
            seen = (out.state.clamped_offset().y, out.inner_rect);
        });
        seen
    };
    run(Vec::new());
    let (top, area) = run(Vec::new());
    assert_eq!(top, 0.0);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -120.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    run(vec![Event::PointerMoved(area.center()), wheel]);
    let mut offset = 0.0;
    for _ in 0..40 {
        offset = run(Vec::new()).0;
    }
    assert!(offset > 60.0, "the wheel scrolled the rows by {offset}");
    assert!(actions.is_empty(), "{actions:?}");
    assert!(DragAndDrop::payload::<SessionDrag<u32>>(&ctx).is_none());
}

#[test]
fn rows_kept_out_of_dragging_still_open_and_the_rest_still_drag() {
    let ctx = context();
    let pinned = [
        SessionRow::new(100_u32, "Inbox").kind(RowKind::Inbox),
        SessionRow::new(101_u32, "Create desk").kind(RowKind::Pinned),
    ];
    let rows = drag_rows();
    let sections = [SessionSection {
        title: "Today".into(),
        rows: &rows,
        collapsed_by_default: false,
    }];
    let sessions_only = |key: &u32| *key < 100;
    let actions = std::cell::RefCell::new(Vec::new());
    let list = std::cell::Cell::new(Id::NULL);
    let draw = |ui: &mut Ui| {
        list.set(list_id(ui));
        let response = SessionList::<u32, u8>::new("list", &sections)
            .pinned(&pinned)
            .draggable(true)
            .row_draggable(&sessions_only)
            .show_response(ui);
        actions.borrow_mut().extend(listed(response));
    };
    frame(&ctx, 400.0, Vec::new(), draw);
    frame(&ctx, 400.0, Vec::new(), draw);
    let drag = |key: u32| {
        let from = rect_of_id(&ctx, row_id(list.get(), &key)).center();
        let to = from + vec2(60.0, 0.0);
        for events in [
            vec![Event::PointerMoved(from), press(from, true)],
            vec![Event::PointerMoved(from + vec2(30.0, 0.0))],
            vec![Event::PointerMoved(to)],
        ] {
            frame(&ctx, 400.0, events, draw);
        }
        let carried = DragAndDrop::payload::<SessionDrag<u32>>(&ctx).map(|p| p.0);
        frame(&ctx, 400.0, vec![press(to, false)], draw);
        frame(&ctx, 400.0, Vec::new(), draw);
        carried
    };
    assert_eq!(drag(101), None, "an action row carries nothing");
    assert!(actions.borrow().is_empty(), "{:?}", actions.borrow());
    assert_eq!(drag(5), Some(5));
    assert_eq!(*actions.borrow(), vec![Listed::Drag(5)]);
    actions.borrow_mut().clear();
    let row = rect_of_id(&ctx, row_id(list.get(), &101_u32));
    click(&ctx, 400.0, row.center(), draw);
    assert_eq!(
        *actions.borrow(),
        vec![Listed::Action(SessionListAction::Open(101))]
    );
}

/// A card in a pane beside others: view menu, status, title, jump, tool calls, More and close, no drawer button.
fn pane_card(one_row: bool) -> Chrome {
    Chrome {
        leading: Vec::new(),
        close: true,
        drag: true,
        one_row,
        ..Chrome::new()
    }
}

/// Where a settled card drew its title row's parts.
struct Laid {
    card: Rect,
    view: Rect,
    status: Rect,
    title: Rect,
    /// The jump group's left edge, its label included.
    jump: f32,
    prev: Rect,
    next: Rect,
    tools: Rect,
    more: Rect,
    close: Rect,
}

impl Laid {
    fn of(ctx: &Context, chrome: &Chrome, width: f32) -> Self {
        let (texts, id, response) = settle(ctx, chrome, width, false);
        let at = |part| rect_of_id(ctx, part);
        let prev = at(id.with("nav_prev"));
        let label = texts.iter().find(|(t, _)| t == "Your messages");
        Self {
            card: response.rect,
            view: at(id.with("view")),
            status: at(id.with("status")),
            title: at(id.with("title")),
            jump: label.map_or(prev.left(), |(_, r)| r.left().min(prev.left())),
            prev,
            next: at(id.with("nav_next")),
            tools: at(id.with(("trail", 0))),
            more: at(id.with("more")),
            close: at(id.with("close")),
        }
    }

    /// Whether every part sits on the title's row.
    fn one_row(&self) -> bool {
        let y = self.title.center().y;
        [
            self.view,
            self.status,
            self.prev,
            self.next,
            self.tools,
            self.more,
            self.close,
        ]
        .iter()
        .all(|r| r.y_range().contains(y))
    }

    /// Whether the chrome sits on a row above the title and the jump beside the title.
    fn split(&self) -> bool {
        [self.view, self.tools, self.more, self.close]
            .iter()
            .all(|r| r.bottom() <= self.title.top())
            && self.next.y_range().contains(self.title.center().y)
    }

    /// Room between the status and the jump the title row leaves the title.
    fn title_room(&self, gap: f32) -> f32 {
        self.jump - self.status.right() - 2.0 * gap
    }

    /// The card, every part and the jump group's left edge.
    fn parts(&self) -> ([Rect; 9], f32) {
        let parts = [
            self.card,
            self.view,
            self.status,
            self.title,
            self.prev,
            self.next,
            self.tools,
            self.more,
            self.close,
        ];
        (parts, self.jump)
    }
}

#[test]
fn a_one_row_card_keeps_its_chrome_beside_the_title_down_to_three_control_heights() {
    let m = metrics::Metrics::for_density(Density::Regular);
    let (min, step) = (3.0 * m.control_h, 4.0);
    let one_h = m.control_h + 2.0 * m.gap.y;
    let two_h = 2.0 * m.control_h + (m.gap.y / 2.0).round() + 2.0 * m.gap.y;
    let (ctx, plain_ctx) = (context(), context());
    let (card, plain) = (pane_card(true), pane_card(false));
    let mut first = None;
    let mut width = 300.0;
    while width <= 700.0 {
        let laid = Laid::of(&ctx, &card, width);
        let compact = BarLayout::for_width(laid.card.width(), m.control_h).compact();
        assert!(
            laid.one_row() != laid.split(),
            "{width}: neither one row nor split"
        );
        if laid.split() {
            assert!(
                first.is_none(),
                "{width}: the card splits again after one row from {first:?}"
            );
            if compact {
                assert!(
                    (laid.card.height() - two_h).abs() < 0.5,
                    "{width}: {}",
                    laid.card.height()
                );
            }
            width += step;
            continue;
        }
        first.get_or_insert(width);
        let order = [
            laid.view,
            laid.status,
            laid.title,
            laid.prev,
            laid.next,
            laid.tools,
            laid.more,
            laid.close,
        ];
        for pair in order.windows(2) {
            assert!(
                pair[0].right() <= pair[1].left() + 0.5,
                "{width}: {:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
        assert!(
            laid.card.contains_rect(laid.view) && laid.card.contains_rect(laid.close),
            "{width}: the chrome is cut by the card {:?}",
            laid.card
        );
        assert!(
            laid.title_room(m.gap.x) >= min - 0.5,
            "{width}: the title gets {}",
            laid.title_room(m.gap.x)
        );
        if compact {
            assert!(
                (laid.card.height() - one_h).abs() < 0.5,
                "{width}: one row is {} tall",
                laid.card.height()
            );
        }
        width += step;
    }
    let first = first.expect("the card never fits one row");
    let at = Laid::of(&ctx, &card, first);
    assert!(
        at.title_room(m.gap.x) < min + step + 1.0,
        "the card stayed split while its title had {} points",
        at.title_room(m.gap.x)
    );
    assert!(
        Laid::of(&plain_ctx, &plain, first).split(),
        "a card not kept to one row already fits one row at {first}"
    );
    let full = rect_of(&settle(&ctx, &card, 900.0, false).0, TITLE).width();
    let cut = rect_of(&settle(&ctx, &card, first, false).0, TITLE).width();
    assert!(
        cut < full - 1.0,
        "the title is not cut short at {first}: {cut} of {full}"
    );
}

#[test]
fn the_view_menu_keeps_its_label_on_one_row_while_the_title_keeps_its_room() {
    let m = metrics::Metrics::for_density(Density::Regular);
    let min = 3.0 * m.control_h;
    let ctx = context();
    let card = pane_card(true);
    let label_w = Laid::of(&ctx, &card, 700.0).view.width();
    let mut rows = Vec::new();
    let mut width = 300.0;
    while width <= 700.0 {
        let (texts, _, _) = settle(&ctx, &card, width, false);
        let laid = Laid::of(&ctx, &card, width);
        if laid.one_row() {
            rows.push((width, has(&texts, "Chats"), laid));
        }
        width += 4.0;
    }
    let slim_w = rows
        .iter()
        .find(|(_, labelled, _)| !labelled)
        .map(|(_, _, laid)| laid.view.width())
        .expect("the view menu never goes slim on one row");
    assert!(slim_w < label_w - 1.0, "{slim_w} vs {label_w}");
    for (width, labelled, laid) in &rows {
        let room = laid.title_room(m.gap.x);
        if *labelled {
            assert!(
                room >= min - 0.5,
                "the label took the title's room at {width}: {room}"
            );
        } else {
            assert!(
                room - (label_w - slim_w) < min + 0.5,
                "the label went at {width} although the title kept {room}"
            );
        }
    }
    let plain = pane_card(false);
    let plain_ctx = context();
    assert!(
        rows.iter().any(|(width, labelled, _)| {
            let (texts, _, _) = settle(&plain_ctx, &plain, *width, false);
            *labelled && Laid::of(&plain_ctx, &plain, *width).one_row() && !has(&texts, "Chats")
        }),
        "the one-row card never keeps the label a plain card drops"
    );
}

#[test]
fn a_one_row_card_folds_its_labels_where_a_card_that_splits_does() {
    // The texts painted besides the view label and the title, which the label can cut.
    fn others(texts: &[(String, Rect)]) -> Vec<String> {
        texts
            .iter()
            .map(|(t, _)| t.clone())
            .filter(|t| t != "Chats" && !TITLE.starts_with(t.trim_end_matches('\u{2026}')))
            .collect()
    }
    let (ctx, plain_ctx) = (context(), context());
    let (card, plain) = (pane_card(true), pane_card(false));
    let (mut compared, mut kept) = (0, 0);
    let mut width = 300.0;
    while width <= 700.0 {
        let laid = Laid::of(&plain_ctx, &plain, width);
        if laid.one_row() {
            let (texts, _, _) = settle(&ctx, &card, width, false);
            let (plain_texts, _, _) = settle(&plain_ctx, &plain, width, false);
            if has(&plain_texts, "Chats") {
                assert_eq!(
                    texts, plain_texts,
                    "{width}: a one-row card paints other texts"
                );
                assert_eq!(
                    Laid::of(&ctx, &card, width).parts(),
                    laid.parts(),
                    "{width}: a one-row card lays out its row otherwise"
                );
                compared += 1;
            } else {
                assert_eq!(
                    others(&texts),
                    others(&plain_texts),
                    "{width}: a one-row card folds other labels"
                );
                kept += usize::from(has(&texts, "Chats"));
            }
        }
        width += 4.0;
    }
    assert!(
        compared > 20,
        "the plain card is one row at {compared} widths"
    );
    assert!(
        kept > 0,
        "the one-row card never keeps a label the plain card drops"
    );
}

/// Leading content of the sample app bars: a drawer button.
const DRAWER: &str = "Drawer";

/// Draws an app bar with a drawer button, the view menu and a close button; with a drag handle when `drag`.
fn handle_bar(
    ui: &mut Ui,
    views: &[ViewItem<'static, u8>],
    drag: bool,
) -> AppBarResponse<u8, &'static str> {
    let close = [BarButton::new("close", icons::X, CLOSE_TIP)];
    ChatAppBar::new("app")
        .view(ViewMenu::new(0, views))
        .trailing(&close)
        .drag_handle(drag)
        .show_response(ui, |ui| {
            let _ = ui.button(DRAWER);
        })
}

/// Presses at `from`, moves by each of `steps`, then releases; returns the app bar's responses.
fn drag_app_bar(
    ctx: &Context,
    views: &[ViewItem<'static, u8>],
    drag: bool,
    from: Pos2,
    steps: &[egui::Vec2],
) -> Vec<AppBarResponse<u8, &'static str>> {
    drag_bar(ctx, 600.0, from, steps, |ui| handle_bar(ui, views, drag))
}

/// Presses at `from` in frames `width` wide, moves by each of `steps`, then releases; returns what `bar` reported.
fn drag_bar(
    ctx: &Context,
    width: f32,
    from: Pos2,
    steps: &[egui::Vec2],
    mut bar: impl FnMut(&mut Ui) -> AppBarResponse<u8, &'static str>,
) -> Vec<AppBarResponse<u8, &'static str>> {
    let mut out = Vec::new();
    let mut run = |events: Vec<Event>| {
        frame(ctx, width, events, |ui| out.push(bar(ui)));
    };
    run(vec![Event::PointerMoved(from), press(from, true)]);
    for step in steps {
        run(vec![Event::PointerMoved(from + *step)]);
    }
    let last = from + steps.last().copied().unwrap_or_default();
    run(vec![press(last, false)]);
    run(Vec::new());
    out
}

/// The app bar's parts once settled: drawer, view trigger, close and a bare point between them.
fn handle_bar_parts(ctx: &Context, views: &[ViewItem<'static, u8>], drag: bool) -> [Rect; 4] {
    let mut texts = Vec::new();
    let mut id = None;
    for _ in 0..3 {
        texts = frame(ctx, 600.0, Vec::new(), |ui| {
            id = Some(ui.make_persistent_id(IdSalt::new("app")));
            let _ = handle_bar(ui, views, drag);
        });
    }
    let id = id.expect("the frame ran");
    let view = rect_of_id(ctx, id.with("view"));
    let close = rect_of_id(ctx, id.with(("button", 0)));
    let bare = Rect::from_center_size(
        Pos2::new((view.right() + close.left()) / 2.0, view.center().y),
        vec2(2.0, 2.0),
    );
    [rect_of(&texts, DRAWER), view, close, bare]
}

#[test]
fn an_app_bar_with_a_drag_handle_drags_from_its_background_and_never_from_its_controls() {
    let views = views();
    let ctx = context();
    let [drawer, view, close, bare] = handle_bar_parts(&ctx, &views, true);
    let steps = [vec2(3.0, 0.0), vec2(20.0, 2.0), vec2(40.0, 4.0)];
    let out = drag_app_bar(&ctx, &views, true, bare.center(), &steps);
    assert_eq!(out.iter().filter(|r| r.drag_started).count(), 1, "{out:?}");
    assert!(out.iter().all(|r| r.action.is_none() && !r.clicked));
    for (name, part) in [("drawer", drawer), ("view menu", view), ("close", close)] {
        let out = drag_app_bar(&ctx, &views, true, part.center(), &steps);
        assert!(
            out.iter().all(|r| !r.drag_started),
            "a press on the {name} dragged the bar: {out:?}"
        );
    }
    let mut out = Vec::new();
    click(&ctx, 600.0, bare.center(), |ui| {
        out.push(handle_bar(ui, &views, true))
    });
    assert!(out.iter().any(|r| r.clicked), "{out:?}");
    assert!(out.iter().all(|r| !r.drag_started && r.action.is_none()));
    let mut out = Vec::new();
    click(&ctx, 600.0, close.center(), |ui| {
        out.push(handle_bar(ui, &views, true))
    });
    let actions: Vec<_> = out.iter().filter_map(|r| r.action.clone()).collect();
    assert_eq!(actions, vec![AppBarAction::Button("close")]);
    let row = out.last().expect("the frame ran").rect;
    assert!(
        row.contains_rect(view) && row.contains_rect(close),
        "{row:?}"
    );
}

/// Draws a draggable app bar with the view menu, the detail and Thinking switches and a close button.
fn switch_bar(ui: &mut Ui, views: &[ViewItem<'static, u8>]) -> AppBarResponse<u8, &'static str> {
    let close = [BarButton::new("close", icons::X, CLOSE_TIP)];
    let (mut detail, mut thinking) = (DetailLevel::Simple, true);
    ChatAppBar::new("app")
        .view(ViewMenu::new(0, views))
        .detail(&mut detail)
        .thinking(&mut thinking)
        .trailing(&close)
        .drag_handle(true)
        .show_response(ui, |_| {})
}

/// Settles the switch bar `width` wide; returns its texts and its id.
fn settle_switch_bar(
    ctx: &Context,
    views: &[ViewItem<'static, u8>],
    width: f32,
) -> (Vec<(String, Rect)>, Id) {
    let mut texts = Vec::new();
    let mut id = None;
    for _ in 0..3 {
        texts = frame(ctx, width, Vec::new(), |ui| {
            id = Some(ui.make_persistent_id(IdSalt::new("app")));
            let _ = switch_bar(ui, views);
        });
    }
    (texts, id.expect("the frame ran"))
}

#[test]
fn an_app_bar_with_a_drag_handle_never_drags_from_its_view_switches() {
    let views = views();
    let ctx = context();
    let steps = [vec2(3.0, 0.0), vec2(20.0, 2.0), vec2(40.0, 4.0)];
    let starts =
        |out: &[AppBarResponse<u8, &'static str>]| out.iter().filter(|r| r.drag_started).count();
    let (texts, id) = settle_switch_bar(&ctx, &views, 900.0);
    let view = rect_of_id(&ctx, id.with("view"));
    let simple = rect_of(&texts, "Simple");
    let bare = Pos2::new((view.right() + simple.left()) / 2.0, view.center().y);
    let out = drag_bar(&ctx, 900.0, bare, &steps, |ui| switch_bar(ui, &views));
    assert_eq!(starts(&out), 1, "a drag from bare background: {out:?}");
    for name in ["Thinking", "Simple", "Detailed"] {
        let from = rect_of(&texts, name).center();
        let out = drag_bar(&ctx, 900.0, from, &steps, |ui| switch_bar(ui, &views));
        assert_eq!(
            starts(&out),
            0,
            "a press on {name:?} dragged the bar: {out:?}"
        );
    }

    let (texts, id) = settle_switch_bar(&ctx, &views, 400.0);
    assert!(!has(&texts, "Thinking"), "the switches show at 400");
    let options = rect_of_id(&ctx, id.with("view_options"));
    let out = drag_bar(&ctx, 400.0, options.center(), &steps, |ui| {
        switch_bar(ui, &views)
    });
    assert_eq!(
        starts(&out),
        0,
        "a press on View options dragged the bar: {out:?}"
    );
}

#[test]
fn an_app_bar_without_a_drag_handle_lays_out_as_before_and_never_drags() {
    let views = views();
    let (ctx, plain) = (context(), context());
    let parts = handle_bar_parts(&ctx, &views, false);
    let mut before = None;
    for _ in 0..3 {
        frame(&plain, 600.0, Vec::new(), |ui| {
            let close = [BarButton::new("close", icons::X, CLOSE_TIP)];
            let _ = ChatAppBar::new("app")
                .view(ViewMenu::new(0, &views))
                .trailing(&close)
                .show(ui, |ui| {
                    let _ = ui.button(DRAWER);
                });
            before = Some(ui.make_persistent_id(IdSalt::new("app")));
        });
    }
    let id = before.expect("the frame ran");
    assert_eq!(rect_of_id(&plain, id.with("view")), parts[1]);
    assert_eq!(rect_of_id(&plain, id.with(("button", 0))), parts[2]);
    let steps = [vec2(3.0, 0.0), vec2(20.0, 2.0), vec2(40.0, 4.0)];
    let out = drag_app_bar(&ctx, &views, false, parts[3].center(), &steps);
    assert!(out.iter().all(|r| !r.drag_started && !r.clicked), "{out:?}");
}

#[test]
fn the_drag_ghost_paints_its_title_beside_the_pointer_above_the_page() {
    let ctx = context();
    let at = Pos2::new(120.0, 80.0);
    let draw = |ui: &mut Ui| {
        crate::chat::paint_drag_ghost(
            ui,
            Id::unique("ghost-row"),
            "Spawned Beauvoir",
            SessionStatus::Working,
        );
        ui.label("Under the ghost");
    };
    frame(&ctx, 600.0, vec![Event::PointerMoved(at)], draw);
    let texts = frame(&ctx, 600.0, vec![Event::PointerMoved(at)], draw);
    let ghost = texts
        .iter()
        .position(|(t, _)| t == "Spawned Beauvoir")
        .expect("the ghost names the row");
    let pill = texts[ghost].1;
    assert!(
        pill.left() > at.x
            && pill.left() - at.x < 80.0
            && pill.top() > at.y
            && pill.top() - at.y < 40.0,
        "the ghost at {pill:?} is not beside the pointer at {at:?}"
    );
    let under = texts
        .iter()
        .position(|(t, _)| t == "Under the ghost")
        .expect("the page is drawn");
    assert!(ghost > under, "the ghost is painted under the page");
    let away = context();
    let none = frame(&away, 600.0, Vec::new(), draw);
    assert!(
        !has(&none, "Spawned Beauvoir"),
        "a ghost painted with no pointer"
    );
}
