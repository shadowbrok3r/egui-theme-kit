//! Split panes on egui_tiles in the kit chrome: drag a session from the list onto a pane edge or right-click it to open it beside a pane, drag a pane by its handle to move it, and press Ctrl+Alt+T for the Theme panel.

use std::collections::HashMap;

use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Context, CursorIcon, DragAndDrop, Frame, Id, Layout,
    Order, Panel, RichText, ScrollArea, Sense, Slider, TextEdit, Ui, WidgetText, Window, vec2,
};
use egui_phosphor::regular as icons;
use egui_theme_kit::tiling::{
    self, DropOptions, PaneAction, PaneHost, Side, TilesOptions, TilesStyle,
    egui_tiles::{TileId, Tree},
};
use egui_theme_kit::{FontConfig, KitConfig, Metrics, Tokens, cli, debug_panel, glass};

/// Most panes the layout holds.
const MAX_PANES: usize = 4;
/// Smallest half a split leaves.
const MIN_HALF: f32 = 160.0;
/// Messages each fake session shows.
const MESSAGES: usize = 40;

/// Fake sessions: title and status.
const SESSIONS: [(&str, &str); 6] = [
    ("Refactor the parser", "Running"),
    ("Fix the flaky upload test", "Idle"),
    ("Draft the release notes", "Waiting for approval"),
    ("Profile the renderer", "Idle"),
    ("Migrate the settings store", "Running"),
    ("Review dependency bumps", "Done"),
];

/// A session row dragged from the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SessionDrag(usize);

fn tree_id() -> Id {
    Id::unique("tiles_example.tree")
}

/// Session 0 on the left, 1 above 2 on the right.
fn initial_tree() -> Tree<usize> {
    let mut tree = tiling::single(tree_id(), 0);
    if let Some(first) = tree.root
        && let Ok(second) = tiling::insert_beside(&mut tree, first, Side::Right, 1, 0.5)
    {
        let _ = tiling::insert_beside(&mut tree, second, Side::Bottom, 2, 0.5);
    }
    tree
}

struct App {
    ctx: Context,
    tree: Tree<usize>,
    focused: Option<TileId>,
    drafts: HashMap<usize, String>,
    cards: bool,
    centre_drops: bool,
    move_panes: bool,
    tile_drags: bool,
    gap: f32,
    dump: bool,
}

fn font_config() -> FontConfig {
    FontConfig::new().installer(|fonts| {
        egui_phosphor::add_to_fonts(fonts, egui_phosphor::Variant::Regular);
    })
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_theme_kit::init(cc, KitConfig::default().fonts(font_config()));
        let tree = initial_tree();
        Self {
            ctx: cc.egui_ctx.clone(),
            focused: tree.root,
            tree,
            drafts: HashMap::new(),
            cards: false,
            centre_drops: true,
            move_panes: true,
            tile_drags: false,
            gap: TilesStyle::from_ctx(&cc.egui_ctx).gap,
            dump: false,
        }
    }

    /// The focused pane and its rect, or the first pane.
    fn focused_pane(&self) -> Option<(TileId, egui::Rect)> {
        let panes = tiling::visible_panes(&self.tree);
        self.focused
            .and_then(|f| panes.iter().find(|(t, _)| *t == f))
            .or(panes.first())
            .copied()
    }

    /// Opens `session` on `side` of `target`, in `target` itself for the centre, or focuses the pane already showing it.
    fn open(&mut self, session: usize, target: TileId, side: Side) {
        if let Some(tile) = self.tree.tiles.find_pane(&session) {
            self.focused = Some(tile);
            return;
        }
        match tiling::insert_beside(&mut self.tree, target, side, session, 0.5) {
            Ok(tile) => self.focused = Some(tile),
            Err(session) => {
                if let Some(pane) = tiling::pane_mut(&mut self.tree, target) {
                    *pane = session;
                    self.focused = Some(target);
                }
            }
        }
    }

    /// Opens `session` on `side` of the focused pane, or to its side that fits when `side` is `None`.
    fn open_beside(&mut self, session: usize, side: Option<Side>) {
        if self.tree.is_empty() {
            self.tree = tiling::single(tree_id(), session);
            self.focused = self.tree.root;
            return;
        }
        if let Some((target, rect)) = self.focused_pane() {
            let side = side.unwrap_or_else(|| tiling::open_side(rect, MIN_HALF));
            self.open(session, target, side);
        }
    }

    /// Shows `session` in the focused pane.
    fn open_here(&mut self, session: usize) {
        match self.focused_pane() {
            Some((target, _)) => self.open(session, target, Side::Center),
            None => self.open_beside(session, None),
        }
    }

    fn has_room(&self) -> bool {
        tiling::pane_count(&self.tree) < MAX_PANES
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let unopened = (0..SESSIONS.len()).find(|s| self.tree.tiles.find_pane(s).is_none());
            let room = self.has_room() && unopened.is_some();
            for (label, icon, side) in [
                ("Split right", icons::SQUARE_SPLIT_HORIZONTAL, Side::Right),
                ("Split down", icons::SQUARE_SPLIT_VERTICAL, Side::Bottom),
            ] {
                if ui
                    .add_enabled(room, Button::new(format!("{icon} {label}")))
                    .clicked()
                    && let Some(session) = unopened
                {
                    self.open_beside(session, Some(side));
                }
            }
            let close = Button::new(format!("{} Close focused", icons::X));
            if ui.add_enabled(!self.tree.is_empty(), close).clicked()
                && let Some((tile, _)) = self.focused_pane()
            {
                tiling::close_pane(&mut self.tree, tile, &tiling::SPLIT);
            }
            if ui
                .button(format!("{} Reset", icons::ARROW_COUNTER_CLOCKWISE))
                .clicked()
            {
                self.tree = initial_tree();
                self.focused = self.tree.root;
            }
            ui.toggle_value(
                &mut self.dump,
                format!("{} Dump tree", icons::TREE_STRUCTURE),
            );
            ui.separator();
            ui.checkbox(&mut self.cards, "Cards");
            ui.checkbox(&mut self.centre_drops, "Centre drops");
            ui.checkbox(&mut self.move_panes, "Move panes");
            ui.checkbox(&mut self.tile_drags, "egui_tiles drags")
                .on_hover_text("egui_tiles' own drags; a drop on a pane centre stacks tabs");
            ui.add(Slider::new(&mut self.gap, 0.0..=16.0).text("Gap"));
            let count = tiling::pane_count(&self.tree);
            ui.label(RichText::new(format!("{count} / {MAX_PANES} panes")).weak());
        });
    }

    fn session_list(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Sessions").strong());
        ui.label(
            RichText::new("Drag a row onto a pane edge, or right-click it.")
                .weak()
                .small(),
        );
        ui.separator();
        for (session, (title, status)) in SESSIONS.iter().enumerate() {
            let shown = self.tree.tiles.find_pane(&session).is_some();
            let row = ui.add(
                Button::selectable(shown, format!("{title}\n{status}"))
                    .sense(Sense::click_and_drag()),
            );
            if row.drag_started() {
                DragAndDrop::set_payload(ui.ctx(), SessionDrag(session));
            }
            if row.dragged()
                && let Some(pos) = ui.ctx().pointer_interact_pos()
            {
                egui::Area::new(Id::unique(("tiles_example.ghost", session)))
                    .order(Order::Tooltip)
                    .pivot(Align2::LEFT_CENTER)
                    .current_pos(pos + vec2(14.0, 0.0))
                    .interactable(false)
                    .show(ui.ctx(), |ui| {
                        Frame::popup(ui.style()).show(ui, |ui| ui.label(*title));
                    });
            }
            if row.clicked() {
                self.open_here(session);
            }
            row.context_menu(|ui| {
                let room = self.has_room();
                if ui
                    .add_enabled(room, Button::new("Open to the side"))
                    .clicked()
                {
                    self.open_beside(session, None);
                }
                if ui.add_enabled(room, Button::new("Open below")).clicked() {
                    self.open_beside(session, Some(Side::Bottom));
                }
                if ui.button("Open here").clicked() {
                    self.open_here(session);
                }
            });
        }
    }

    fn panes(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut style = if self.cards {
            TilesStyle::cards(&ctx)
        } else {
            TilesStyle::from_ctx(&ctx)
        };
        style.gap = self.gap;
        if self.tree.is_empty() {
            let (_, dropped) = ui.dnd_drop_zone::<SessionDrag, _>(Frame::NONE, |ui| {
                ui.centered_and_justified(|ui| ui.label("Drag a session here"));
            });
            if let Some(drag) = dropped {
                self.open_beside(drag.0, None);
            }
            return;
        }
        let options = TilesOptions {
            style: Some(style),
            focused: self.focused,
            move_panes: self.move_panes,
            tile_drags: self.tile_drags,
            ..TilesOptions::default()
        };
        let mut host = Sessions {
            drafts: &mut self.drafts,
            focused: self.focused,
            several: tiling::pane_count(&self.tree) > 1,
        };
        let response = tiling::show(ui, &mut self.tree, &mut host, &options);
        if let Some(tile) = response.pressed.or(response.moved.map(|(tile, _)| tile)) {
            self.focused = Some(tile);
        }

        let drop = DropOptions {
            center: self.centre_drops,
            min_half: MIN_HALF,
            ..DropOptions::default()
        };
        let room = self.has_room();
        let dropped =
            tiling::accept_drop::<SessionDrag, _>(ui, &self.tree, &style, &drop, |_, t| {
                t.side == Side::Center || room
            });
        if let Some((drag, target)) = dropped {
            self.open(drag.0, target.tile, target.side);
            ui.ctx().request_repaint();
        }

        let order = tiling::panes_in_order(&self.tree);
        if self.focused.is_none_or(|f| !order.contains(&f)) {
            self.focused = order.first().copied();
        }
    }
}

/// Draws fake sessions into panes.
struct Sessions<'a> {
    drafts: &'a mut HashMap<usize, String>,
    focused: Option<TileId>,
    several: bool,
}

impl PaneHost<usize> for Sessions<'_> {
    fn pane_ui(&mut self, ui: &mut Ui, tile: TileId, session: &mut usize) -> PaneAction {
        let (title, status) = SESSIONS[*session];
        let t = Tokens::get(ui.ctx());
        let m = Metrics::get(ui.ctx());
        let mut action = PaneAction::None;
        Panel::top("bar")
            .resizable(false)
            .frame(Frame::NONE.inner_margin(m.pad))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.several {
                        let grip = egui::Label::new(icons::DOTS_SIX_VERTICAL)
                            .selectable(false)
                            .sense(Sense::drag());
                        let handle = ui
                            .add(grip)
                            .on_hover_cursor(CursorIcon::Grab)
                            .on_hover_text("Drag onto a pane edge to move this pane");
                        if handle.drag_started() {
                            action = PaneAction::DragStarted;
                        }
                    }
                    let ink = if self.focused == Some(tile) {
                        t.text
                    } else {
                        t.text_dim
                    };
                    ui.label(RichText::new(title).strong().color(ink));
                    ui.label(RichText::new(status).small().color(t.text_faint));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.several
                            && ui
                                .add(Button::new(icons::X).frame(false))
                                .on_hover_text("Close")
                                .clicked()
                        {
                            action = PaneAction::Close;
                        }
                    });
                });
            });
        Panel::bottom("compose")
            .resizable(false)
            .frame(Frame::NONE.inner_margin(m.pad))
            .show(ui, |ui| {
                let draft = self.drafts.entry(*session).or_default();
                ui.add(
                    TextEdit::multiline(draft)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Message, kept per session"),
                );
            });
        ScrollArea::vertical()
            .id_salt("messages")
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                Frame::NONE.inner_margin(m.pad).show(ui, |ui| {
                    for i in 1..=MESSAGES {
                        ui.label(format!("{title}: message {i}"));
                    }
                });
            });
        action
    }

    fn title(&mut self, session: &usize) -> WidgetText {
        SESSIONS[*session].0.into()
    }

    fn scope(&mut self, _tile: TileId, session: &usize) -> Option<Id> {
        Some(Id::unique(("tiles_example.session", *session)))
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        glass::poll_outcome(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let started = std::time::Instant::now();
        let ctx = ui.ctx().clone();
        glass::frost_open_windows(&ctx);

        Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        Panel::left("sessions")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| self.session_list(ui));
        CentralPanel::default().show(ui, |ui| self.panes(ui));

        let mut dump = self.dump;
        Window::new("Tree")
            .open(&mut dump)
            .default_pos([260.0, 420.0])
            .default_size(vec2(420.0, 300.0))
            .show(&ctx, |ui| {
                ScrollArea::both().show(ui, |ui| {
                    ui.monospace(format!("{:#?}", self.tree));
                });
            });
        self.dump = dump;

        debug_panel::show(&ctx);
        debug_panel::record_ui_time(&ctx, started.elapsed());
        debug_panel::record_frame_cpu(&ctx, frame.info().cpu_usage);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        egui_theme_kit::save(&self.ctx, storage);
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        #[cfg(feature = "glass")]
        if let Some(gl) = gl {
            glass::shutdown(gl);
        }
        #[cfg(not(feature = "glass"))]
        let _ = gl;
    }
}

fn main() -> eframe::Result {
    let options = cli::Options::from_env().unwrap_or_default();
    match cli::handle_dump(&options, &font_config()) {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(e) => eprintln!("theme dump failed: {e:#}"),
    }
    cli::install(options);

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "egui-theme-kit tiles",
        native,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
