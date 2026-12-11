# egui-theme-kit

A theme and styling system for [egui](https://github.com/emilk/egui) apps, installed with one call. It publishes a color palette and a sizing table on the egui `Context`, restyles the stock widgets from them, and ships fonts, dock/table/toast chrome, presets, saved themes, frosted glass and a debug panel.

![The basic example: dock cards, stock widgets, themed toasts and a token palette](docs/images/basic.png)

## What you get

- **Tokens and metrics.** `Tokens` (semantic colors and radii) and `Metrics` (control heights, paddings, icon sizes) are derived from the installed `egui::Style` and read back anywhere with `Tokens::get(ctx)` / `Metrics::get(ctx)`.
- **Density and text scale.** Three densities (compact, regular, comfortable) and four text scales, switchable at runtime.
- **Stock widget theme.** Buttons, checkboxes, text edits and separators take the kit look without wrapper widgets; classes pick a button kind or opt out.
- **Fonts.** Inter (Regular, Medium, SemiBold) bundled, medium and semibold weight families, and a `FontConfig` builder for your own faces and icon fonts.
- **Presets and saved themes.** A preset registry with 19 built-in looks (Graphite, Studio, Noir, Noir Glass, Frost, five neon glass, four soft glass, Tokyo Night and Storm, Rerun and Rerun OLED, Default egui), `register_preset` for your own, JSON import and export, bare `egui::Style` files accepted.
- **Theme picker.** An embeddable settings panel (`picker::show` / `picker::window`): preset gallery with live miniatures, saved user themes, customization of density, text size, glass and token colors with contrast warnings, import and export. Persistence goes through a small non-blocking `ThemeStore` trait you can implement over any database, including one that opens after the window; `MemoryStore`, `JsonDirStore` and an eframe-storage store are included. The window title and id are configurable.
- **Control kit, title bar and logger (optional).** Painted buttons, toggles, fields, list rows, meters, section headers and a glass card; a custom window title bar with caption buttons, drag and resize edges; an in-app log viewer. Icons are caller-provided, so any icon crate works; with `icon-pack`, `egui-icon-pack` icons convert directly, and `TextButton::icon_tint` / `MenuItem::icon_tone` colour an icon apart from its label.
- **Dashboard and app widgets (optional).** Ring gauges with warn/danger thresholds, sparklines, multi-series line charts with legend and hover values, big value readouts, stat tiles with deltas and sparklines, action tiles, icon chips, status chips, avatars with a stable hue per name, check rows and responsive tile grids; sidebar `NavItem` rows with counts, status dots and an icon-only collapsed mode; a stepper and timeline rows; pulsing `StatusDot`s and `Kbd` keycap hints; a segmented `CodeInput` for one-time and pairing codes (paste, IME and mobile keyboards); a fuzzy-search `CommandPalette` (Ctrl+K) that fits a phone screen; and, with `qr`, a `QrCode` widget. Every one of them is in the controls gallery.
- **Chrome for companion crates.** `egui_dock` styling, `egui-data-table` selection colors, `egui-toast` notifications, including toasts with an action button such as Undo.
- **Split panes (optional).** With `tiles`, the `tiling` module draws an `egui_tiles` tree in the kit look: drop a payload of your own type on a pane edge to split it or on its centre to replace it, move panes by a handle without ever stacking tabs, close panes with their space handed to a neighbour, and keep each pane's widget state through splits and closes. `cargo run -p egui-theme-kit --example tiles --features tiles` shows panes and a session list to drag from; the Theme window's Tools tab opens a live preview.
- **Frosted glass.** Real GPU backdrop blur behind floating surfaces, with a kill switch and a flat-fill fallback.
- **Debug panel.** Ctrl+Alt+T (`debug_panel::set_shortcut` changes or removes it) opens a Theme window: presets, density, text size, glass dials, token swatches, widget gallery, JSON editor and frame timings.
- **CLI switches.** `--theme <file>`, `--theme-dump`, `--theme-panel`, `--no-frost`.

## Workspace crates

| Crate | Role |
|---|---|
| `egui-theme-kit` | the theme system described here |
| [`egui-icon-pack`](crates/egui-icon-pack/README.md) | SVG icon packs: `Icon` painting, widgets, gallery, optional bundled Phosphor Regular set |
| `egui-icon-pack-build` | `build.rs` generator that turns a folder of SVGs into typed `Icon` constants |
| `backdrop-blur-*` | vendored GPU backdrop-blur crates behind the `glass` module |

## Install

```toml
[dependencies]
egui-theme-kit = { git = "https://github.com/shadowbrok3r/egui-theme-kit" }
```

Requires Rust 1.95 or newer (edition 2024) and egui 0.37 (eframe 0.37 with the `eframe` feature). The `egui_dock`, `egui-data-table` and `egui-toast` features pull the author's forks of those crates (branch `egui-037`) from Git, so the dependency is not publishable to crates.io.

Pin a revision for reproducible builds:

```toml
egui-theme-kit = { git = "https://github.com/shadowbrok3r/egui-theme-kit", rev = "<commit>" }
```

### Cargo features

| Feature | Default | Adds |
|---|---|---|
| `eframe` | yes | `init(cc)`, `init_context`, `save`, `EframeStorageStore` and the other eframe-storage functions, `glass::install`, and the blur backend that adopts eframe's glow context |
| `glass` | yes | implies `eframe` and enables eframe's `glow` feature so `init` builds the blur backend from `cc.gl` at startup; also builds the backend on iOS and wasm32 |
| `files` | yes | native import/export dialogs (`rfd`) and the user theme directory (`directories`) |
| `dock` | yes | `dock_style` for `egui_dock` |
| `toast` | yes | themed `egui-toast` notifications and the panel's toast tester |
| `data-table` | yes | `table_style` selection colors for `egui-data-table` |
| `picker` | yes | the theme picker window |
| `controls` | no | painted control kit (buttons, toggles, fields, list rows, meters, glass card, gauges and charts, tiles, nav rows, steppers, status dots, keycaps, code input, command palette) |
| `title-bar-core` | no | custom window title bar with caption buttons, drag area and resize edges and the saved custom-or-system choice (`chrome`) on egui alone, for bevy_egui and other hosts that carry out the viewport commands (implies `controls`) |
| `title-bar` | no | `title-bar-core` and the Windows client-area fix (implies `eframe`) |
| `logger` | no | in-app log viewer (implies `controls`) |
| `icon-pack` | no | `From<egui_icon_pack::Icon>` for `controls::Icon`, a duotone pair when the pack carries a duo layer (implies `controls`) |
| `qr` | no | `controls::QrCode`, a QR code painted from a string as dark modules on a light tile, with the pure-Rust `qrcode` crate (implies `controls`) |
| `tiles` | no | `tiling` and `tiles_style`: split panes on `egui_tiles` from crates.io with kit chrome, drops from outside the tree, and split, move and close helpers; re-exports `egui_tiles` |

The defaults match the author's apps, which use every one of these companions. For a smaller dependency tree use `default-features = false` and enable what you need; the core (tokens, metrics, fonts, widget theme, presets, saved themes, debug panel) needs only `egui`, `egui_extras` and a few small crates (`serde`, `serde_json`, `anyhow`, `log`). An eframe app adds `eframe` (or `glass`, which implies it) for `init(cc)` and eframe storage.

`glass` turns on eframe's `glow` feature, which changes the signature of `eframe::App::on_exit`. An app on the wgpu backend should build with `default-features = false`.

With `eframe`, the blur backend itself is built on every target except iOS and wasm32: without `glass`, it adopts the GL context of the first glow paint that frosts, so an eframe app on glow gets the blur from `features = ["eframe"]` too. Without `eframe` no backend is built and glass surfaces paint the tint only.

## Quick start

```rust
use egui_theme_kit::{KitConfig, debug_panel, glass};

struct App {
    ctx: egui::Context,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_theme_kit::init(cc, KitConfig::default());
        Self { ctx: cc.egui_ctx.clone() }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        glass::poll_outcome(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let started = std::time::Instant::now();
        let ctx = ui.ctx().clone();
        glass::frost_open_windows(&ctx);

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Hello");
            if ui.add(egui_theme_kit::primary_button("Save")).clicked() {}
        });

        debug_panel::show(&ctx);
        debug_panel::record_ui_time(&ctx, started.elapsed());
        debug_panel::record_frame_cpu(&ctx, frame.info().cpu_usage);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        egui_theme_kit::save(&self.ctx, storage);
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            glass::shutdown(gl);
        }
    }
}
```

The per-frame calls are optional: skip `glass::*` and the panel timings if you use neither frosted glass nor the debug panel's readouts. `crates/egui-theme-kit/examples/basic.rs` is a complete app with a dock, toasts and the panel:

```sh
cargo run -p egui-theme-kit --example basic
cargo run -p egui-theme-kit --example basic -- --theme-panel
```

## Bevy and other hosts

Without the `eframe` feature the kit builds on egui alone, so it runs under [bevy_egui](https://github.com/vladbat00/bevy_egui) or any custom loop on egui 0.37, Android included:

```toml
egui-theme-kit = { git = "https://github.com/shadowbrok3r/egui-theme-kit", rev = "<commit>", default-features = false, features = ["controls", "picker", "toast"] }
```

```rust
use std::sync::Arc;
use egui_theme_kit::{KitConfig, store::CachedStore};

// Once, before the first pass of the primary context; `ThemeFile` implements `store::ThemeBackend`.
let store = Arc::new(CachedStore::open(ThemeFile::new(config_dir.join("ui_theme.json"))));
egui_theme_kit::init_ctx(&ctx, KitConfig::new().parse_cli(false).store(store.clone()));
```

- `init_ctx(ctx, cfg)` is `init` without eframe: command-line options (unless `parse_cli(false)`), fonts, the startup theme and the store poll. The startup order is the one in "Persistence and startup order" without eframe storage, so persist through a `ThemeStore` (`CachedStore` over your backend, `MemoryStore`, or `JsonDirStore` with `files`) and bound the exit flush with `CachedStore::flush_within`.
- The kit's per-pass plugins run inside `Context::run_ui`, which bevy_egui calls every pass.
- No blur backend is built: glass surfaces paint the tint only and `glass::support()` is `NotBuilt`. Give the picker `glass_available: Some(|| false)` so it says so, and `presets: Some(presets::is_opaque)` so it leaves out the glass presets, whose translucent windows would show the scene unblurred.
- `debug_panel::set_shortcut(ctx, ..)` moves the panel off Ctrl+Alt+T, which some desktops reserve, or turns the shortcut off.
- Not available without eframe: `init(cc)`, `init_context`, `save`, `EframeStorageStore`, `persist::load_stored`/`resolve_in` (use `persist::resolve_file_in`), `glass::install` and the `title-bar` feature's Windows client-area fix. The title bar itself is in `title-bar-core`; the host carries out its viewport commands and fills the root `ViewportInfo` (see "Bevy and other non-eframe hosts" in [docs/porting-title-bar.md](docs/porting-title-bar.md)).
- Android hosts leave out `files` (no `rfd`); the eframe-free features check for `aarch64-linux-android`.

## Theming concepts

| Concept | What it is | Where it lives |
|---|---|---|
| `Tokens` | Semantic colors (base, raised, field, text, primary, success, warn, error, and so on) and three corner radii. Every color is opaque. | Derived from the installed style; `Tokens::get(ctx)` |
| `Metrics` | Control height, button height, paddings, gaps, window margins, icon sizes, row and bar heights. | Computed from the density; `Metrics::get(ctx)` |
| `Density` | Compact, Regular or Comfortable. Changes geometry only. | `egui_theme_kit::set_density(ctx, d)` |
| `TextScale` | 90, 100, 115 or 130 percent. Changes glyph size on the UI faces by rebuilding the font atlas; it is not a zoom factor. | `egui_theme_kit::set_text_scale(ctx, s)` |

Tokens are colors, metrics are sizes, and the two user knobs are independent: a preset sets the colors, density sets the geometry, text scale sets the type. A `SavedTheme` is the style plus the glass material, density and text scale, serialized as JSON (`saved::theme_to_json` / `theme_from_json`); a bare `egui::Style` file loads too, with Regular density, Normal text scale and the glass material of the matching preset.

Read tokens instead of hard-coding colors:

```rust
let t = egui_theme_kit::tokens(ui.ctx());
ui.painter().rect_filled(rect, t.radius_md, t.raised);
```

### Presets

`presets::apply_preset(ctx, preset)` installs a preset's style, semantic colors and glass material together and keeps the current density and text scale. `presets::apply_saved_theme(ctx, theme)` applies a loaded theme and recognizes which preset it matches.

### Shared desktop and touch appearance

With `picker` enabled, `appearance::ThemeConfig` provides a serializable palette, glass material, control height, text scale and spacing. The same editor works in native Android and desktop hosts. It embeds the Mastertech base style and uses the full picker's searchable preset preview cards; choosing a preset keeps the host's sizing and font preferences.

```rust,ignore
use egui_theme_kit::appearance::{self, Density, ThemeConfig};
let mut config = ThemeConfig::default(); // or deserialize the host's saved settings
config.apply(ctx, Density::Touch);
// Inside the host's settings scroll area:
if appearance::editor(ui, &mut config, Density::Touch) {
    config.apply(ui.ctx(), Density::Touch);
    // Persist config through the app's own settings.
}
```

For a preview browser without a settings editor, retain a `picker::PresetGallery` and call `gallery.show(ui, selected_preset_id)`. It returns the chosen `PresetDef` without changing the live theme; the app applies and saves it. It shares rendering, grouping and search with `picker::show`, and leaves scrolling to its host.

The full picker also supports `PickerOptions::compact` for narrow touch layouts, `glass_available` for a host-provided backdrop renderer, and `presets` to limit the gallery: `presets::is_opaque` leaves out the presets with translucent surfaces. `PresetGallery::with_filter` does the same for the embedded gallery, and `appearance::editor_with_glass(.., false)` hides those presets along with the glass controls. Visual preset recognition ignores host input policy, so changing numeric editing or text-selection behavior does not turn a saved preset into a custom theme.

### Stock widget theme

`widget_theme` registers a theme for egui's built-in `Button`, `Checkbox`, `TextEdit` and `Separator`, so stock widgets already look right. Classes adjust one widget:

```rust
use egui::class::HasClasses as _;
use egui_theme_kit::widget_theme;

ui.add(egui::Button::new("Save").with_class(widget_theme::PRIMARY));
ui.add(egui::Button::new("Delete").with_class(widget_theme::DANGER));
ui.add(egui::Button::new("More").with_class(widget_theme::GHOST));
ui.add(egui::Button::new("Apply").with_class(widget_theme::PROMINENT));
ui.add(egui::Button::new("Plain").with_class(widget_theme::STOCK));
```

`primary_button`, `danger_button`, `ghost_button` and `kit::button(ButtonKind, text)` are shorthands. `widget_theme::set_enabled(ctx, false)` switches the kit look off until the context's memory is reset.

## Chat widgets

With `chat`, the `chat` module holds a transcript, a composer, a session title card, an app bar and a session list. Each widget takes borrowed app data and returns an action. `cargo run -p egui-theme-kit --example chat_demo --features chat,chat-json` shows them all.

- **`SessionBar`**, the title card of the open session: status, a centred title you can rename, a subtitle, option chips, session buttons and a jump through your own messages. It can also carry a pane's chrome:
  - `.leading(&[BarButton])` adds buttons such as the drawer toggle, and `.view(ViewMenu)` adds the page dropdown.
  - `.detail(level)` adds the Simple and Detailed switch, and `.thinking(on)` adds the Thinking switch.
  - `.trailing(&[BarButton])` adds buttons such as a tool calls toggle, and `.closable(tip)` adds a close button.
  - `.drag_handle(true)` makes the card's background a drag handle.
  - `.one_row(true)` keeps the chrome on the title row of a narrow card, as in a pane beside others, while the title still gets three control heights, cut short with an ellipsis; the switches and the jump label fold at the same widths as without it, and the view menu keeps its label while the title keeps those three heights.
  - `.max_layout(layout)` lays the card out no fuller than `layout` at any width, as for a pane stacked under another; `BarLayout::Compact` keeps it to one title line.

  Leading and trailing buttons, the view menu and close never fold. As the card narrows, the switches, session buttons and chips fold into More, the jump drops its label and the view menu shows only its icon and count. A phone-width card then moves its chrome to a row above the title. The card measures the status label with every digit at its widest and every number at least two digits long, and keeps, for each status, the widest label it has shown for the session, so a ticking timer does not reflow it. `show` returns what the card's own controls did (`SessionBarAction`, unchanged). `show_response` returns that action, the chrome's action (`ChromeAction`: a view picked, a switch changed or Close), whether a background drag started (it needs a press outside every control and movement past the click distance), whether the background was clicked, and the card's rect. A press just beside a button still reaches the button. Every id comes from the card's salt, so two cards can share a frame, one per pane.
- **`ChatAppBar`**, the flat bar for pages that show no session: view menu, switches and trailing buttons. `.drag_handle(true)` makes its background a drag handle as on the card, and `show_response` reports the action, a background drag start or click, and the bar's row; a press on the leading content, the view menu or a button never drags it.
- **`SessionList`**, pinned rows and foldable sections of sessions:
  - Rows can nest sub-agents as a tree.
  - The list can show a search field, row menus and an icon-only mode.
  - `.open_keys(&keys)` marks rows open in other panes with a faint accent bar and keeps their parents unfolded.
  - `.draggable(on)` turns rows into drag sources. A drag carries a `SessionDrag(key)` payload, and `show_response` reports the dragged row's key in `dragged`; `show` and `SessionListAction` are unchanged. The kit does not check the screen: pass `false` on a touch screen, where a dragging row takes over the list's drag-to-scroll. `.row_draggable(&|key| ..)` keeps rows such as pinned actions out of it.
  - `paint_drag_ghost(ui, id, title, status)` paints the pill a dragged row shows beside the pointer, for drag sources of your own.

## Fonts and icons

`init` installs Inter as the first `Proportional` face, adds the `medium` and `semibold` families (`fonts::medium(size)`, `fonts::semibold(size)`, `RichText::medium()` and `.semibold()` from `RichTextExt`), and keeps egui's default faces as fallbacks. Inter's Private Use Area mappings are removed in memory so an icon font placed behind it owns those codepoints.

Add your own faces and an icon font through `KitConfig`:

```rust
use egui_theme_kit::{FontConfig, KitConfig};

static MONO: &[u8] = include_bytes!("../assets/MyMono-Regular.ttf");

let fonts = FontConfig::new()
    .face("MyMono", MONO)
    .monospace_first("MyMono")
    .family("Display", ["MyMono"])
    .installer(|fonts| egui_phosphor::add_to_fonts(fonts, egui_phosphor::Variant::Regular));

egui_theme_kit::init(cc, KitConfig::default().fonts(fonts));
```

Order of application: extra faces, the monospace list, named families, `installers` in order, then Inter. Installers are plain `fn(&mut FontDefinitions)` hooks, so an icon pack's `install_fonts` plugs in directly. A family that names a face nobody registered is pruned with a warning rather than crashing. `FontConfig::face_stripped` removes a face's Private Use Area mappings the same way Inter's are.

The registered config survives an egui memory reset and is reused whenever the text scale changes, so icon fonts stay installed across rescales.

## Toasts

With `toast`, `toast::style(Toasts::new())` draws `egui-toast` notifications in the kit look: a status dot, the message and a dismiss button. `toast::action_toast` adds a button such as Undo, and `toast::take_actions` reports the clicked ones:

```rust
use egui_theme_kit::toast::{self, ToastAction};

let undo = ToastAction::new("Undo", undo_id).icon(icons::ARROW_U_UP_LEFT);
toasts.add(toast::action_toast(ctx, ToastKind::Info, "Deleted layer \"Arm Sway\"", undo, 8.0));
// after toasts.show(ui):
for id in toast::take_actions(ctx) {
    // run the undo `id` names
}
```

An action toast stays up at least `toast::ACTION_MIN_SECS` (6 s), its time runs only while the pointer is off it, and a click on its body does not close it. `toast::close_action(ctx, id)` closes it from code, for example once Ctrl+Z ran the same undo. The icon is any `ImageSource`, an `egui_icon_pack::Icon` included.

## Frosted glass

Surfaces frost when the active theme carries a glass material (`glass::params(ctx)`): `blur_radius`, a `tint` film, `corner_radius` and `presence`. Floating windows frost automatically once `glass::frost_open_windows(ctx)` runs each frame; for your own panels use `glass::glass_frame` or `glass::frost(ui, rect)`.

Caveats:

- **Glow only.** The backend is a grab-pass over eframe's glow renderer. Under wgpu every frost call is a no-op and surfaces paint flat fills.
- **Needs a GL 3.3 / GLES 3.0 context.** With the `glass` feature `init` builds the backend from `cc.gl`; without it the backend builds itself from the GL context of the first glow paint that frosts. Software GL works but is slow.
- **Ask why it is off.** `glass::support()` returns `Ready`, `Pending` (not built yet), `NotBuilt` (iOS or wasm32 without `glass`), `NotGlow` (no glow paint ran) or `Unsupported` with the GL error; `glass::status().notice()` is the matching settings note, and only `Unsupported` is reported as a limit of the host.
- **Wire the frame hooks.** `glass::poll_outcome(ctx)` in `App::logic`, `glass::frost_open_windows(ctx)` at the top of `App::ui`, and `glass::shutdown(gl)` in `App::on_exit`.
- **Kill switch.** Three consecutive failed frames disable frosting for the process; `glass::disable(reason)` and `glass::reenable()` do it by hand.
- **Opt out.** `--no-frost` on the command line or `EGUI_THEME_KIT_NO_FROST=1` in the environment turns frosting off for the run.

`frost_open_windows` covers windows and popups. A popup, menu, combo list or tooltip (a small `Foreground` or `Tooltip` surface) frosts on a layer glued directly beneath it, so it blurs everything under it, windows included. When the blur cannot run (no GL backend, `--no-frost`, the kill switch) that layer is filled opaque from `Tokens::window` instead, so text underneath never shows through a translucent glass fill. A surface that covers most of the viewport is a veil, not a popup, and keeps the window treatment. `cargo run -p egui-theme-kit --example glass_popups -- --preset frost` shows a menu, a combo list and a tooltip over dense text.

![Popups over window text, before and after, with and without the blur](docs/images/glass-popups.png)

## Custom title bar

The `title-bar` feature draws the window's top strip inside egui, so every app can share one title bar: a mark, your own controls (a menu bar goes in the left slot, status in the right), the title, minimize / maximize / close buttons, a drag area and resize edges. The user can switch back to the system title bar at any time, live or with a flag.

![The frameless example under KWin on X11](docs/images/title-bar-frameless.png)

```toml
egui-theme-kit = { git = "https://github.com/shadowbrok3r/egui-theme-kit", default-features = false, features = ["title-bar", "files"] }
```

```rust
use egui_theme_kit::{
    chrome,
    title_bar::{Side, TitleBar, window_edges, windows::client_area},
};

// main: decide the chrome, build the viewport, fix the Windows client area
let chrome = chrome::resolve_from_process("my-app");
let viewport = chrome::viewport(egui::ViewportBuilder::default().with_inner_size([1000.0, 700.0]), &chrome);
// ... in the app creator: client_area::install(cc); egui_theme_kit::init(cc, KitConfig::default());

// App::ui: the strip first, the resize edges last
let frameless = self.chrome.frameless;
TitleBar::new("my_app.title_bar", "My App")
    .frameless(frameless)
    .show(ui, |ui, side| match side {
        Side::Left => { ui.menu_button("File", |ui| { /* ... */ }); }
        Side::Right => { ui.label("Ready"); }
    });
egui::CentralPanel::default().show(ui, |ui| { /* ... */ });
if frameless {
    window_edges(ui);
}
```

- `chrome::toggle_row` is a menu row that switches the window between the two title bars and remembers the choice in `<config_dir>/<app_id>/window_settings.json`; `chrome::set_frameless` does the same from code.
- `--system-titlebar` or `EGUI_THEME_KIT_SYSTEM_TITLEBAR=1` keeps the system title bar for one launch without touching the saved choice.
- `title_bar::windows::client_area::install(cc)` is the Windows `WM_NCCALCSIZE` fix for undecorated windows; call it on every platform, it does nothing elsewhere.
- Run `cargo run -p egui-theme-kit --example frameless --features title-bar` for a complete app (add `-- --system-titlebar` for the system bar).
- Without eframe (bevy_egui and other hosts) use `title-bar-core`: the same `title_bar` and `chrome` without `client_area`. The host carries out the strip's viewport commands, fills the root `ViewportInfo` and, when it starts a window-manager move or resize, releases the button in its own input state (the kit ends egui's press only); the porting guide lists all three.

[docs/porting-title-bar.md](docs/porting-title-bar.md) is the step-by-step guide for an existing eframe app, with a before/after for the menu bar, the platform notes and the table of what was checked on real window managers (KWin on X11 and Wayland) and what was not (Windows, other desktops).

## Command line and environment

| Switch | Effect |
|---|---|
| `--theme <file.json>` or `--theme=<file.json>` | Apply a theme file at startup; never written back to storage |
| `--theme-dump` | Print the resolved tokens, metrics and fonts as JSON and exit (needs `cli::handle_dump`) |
| `--theme-panel` | Open the Theme window at startup |
| `--no-frost` | Disable the glass pass for this run |
| `--system-titlebar` | Keep the system title bar for this run (read by `chrome::resolve`, not by `cli`) |

| Variable | Effect |
|---|---|
| `EGUI_THEME_KIT_THEME` | Theme file path, the same as `--theme` when the flag is absent |
| `EGUI_THEME_KIT_NO_FROST` | Any value other than empty, `0`, `false`, `off` or `no` disables frosting |
| `EGUI_THEME_KIT_SYSTEM_TITLEBAR` | Same values as above; keeps the system title bar for the run (read by `chrome::resolve`) |

`init` reads the process arguments itself unless you installed options first (set `KitConfig::parse_cli` to `false` to keep it from reading them). To support `--theme-dump`, handle it before opening a window:

```rust
let options = egui_theme_kit::cli::Options::from_env().unwrap_or_default();
if egui_theme_kit::cli::handle_dump(&options, &fonts)? {
    return Ok(());
}
egui_theme_kit::cli::install(options);
```

## Persistence and startup order

`init` applies the first available theme from:

1. the `--theme` file (or `EGUI_THEME_KIT_THEME`),
2. the pinned startup theme, else the active theme, of `KitConfig::store`, when that store is ready,
3. the theme saved in eframe storage (also under `KitConfig::legacy_storage_key` names),
4. `KitConfig::default_theme`,
5. the preset named by `KitConfig::default_preset`,
6. the shipped default.

`egui_theme_kit::save(ctx, storage)` from `App::save` writes the live theme to eframe storage and removes the entries of `legacy_storage_key` names. It writes nothing while the theme came from a `--theme` file, and clears the entry while the theme equals the default of the context, so a later change of the default reaches users who never customized.

### The default theme

`KitConfig::default_theme` (or `default_preset`) is the one place the default is configured. Everything that asks "is this the default?" reads it from the context: `save`, `store::AutoSave`, the picker's reset, the debug panel's "Reset to default" and the startup fallback. Ask the same question yourself with `persist::default_theme_in(ctx)` and `persist::is_default_in(ctx, &theme)`. An app whose default is not Graphite therefore keeps Graphite as a real choice: it is saved, not cleared. `persist::set_default_theme` is deprecated; it only feeds `init` when the config names no default.

### Theme stores

`KitConfig::store` takes an `Arc<dyn store::ThemeStore>`: `MemoryStore`, `JsonDirStore`, `EframeStorageStore`, a `CachedStore` over your own `ThemeBackend` (a database), or your own implementation. `startup::store(ctx)` hands the registered store to UI code, and the debug panel's Themes tab uses it without a `set_store` call. A type that wraps a store forwards the whole trait with `delegate_theme_store!(Wrapper, field)`. The old two-method trait is `startup::store_stub::ThemeStore`, deprecated; `KitConfig::legacy_store` adapts one.

**A store that opens later.** A database often opens after the window does. Build the store with `CachedStore::open_lazy(backend)`: it does no I/O at construction, reports `is_ready() == false`, keeps writes made meanwhile (the newest 256) and replays them ahead of the first read. Call `store.reload()` once the database is usable. `ThemeStore::on_change` wakes the UI when the load finishes, and `init` registers a repaint for it, so no glue thread or channel is needed.

```rust
let store = Arc::new(CachedStore::open_lazy(DbBackend::new(handle)));
egui_theme_kit::init(cc, KitConfig::new().store(store.clone()));
// later, when the database and its schema exist:
store.reload();
```

`cargo run -p egui-theme-kit --example late_store -- --delay 3` shows it in a window: the store opens after the delay and the theme switches without any input, unless the theme was changed first.

`init` also registers a plugin that calls `startup::poll_store(ctx)` at the start of every pass. It compares the store's `revision()` and does nothing unless the store became ready or changed:

| Situation | Result |
|---|---|
| the store becomes ready and the live theme is unchanged since init | the pinned startup theme, else the active theme, is applied once (`StorePoll::Applied`); the source becomes `Stored` |
| the store becomes ready after the user changed the live theme | the user's theme stays; the store receives it through `AutoSave` |
| the store is ready (at init or later), empty, and the live theme is not the default | the live theme is written to the store (`StorePoll::Seeded` when later) |
| the active theme changes in the store later (another window, a `reload`) and the live theme has no unsaved edits | the new theme is applied |
| the run started from `--theme` | nothing is applied or written, ever |

Applying a theme inside a pass discards that pass, so no widget draws once in the old style. `startup::theme_epoch(ctx)` counts the themes the poll applied. `store::AutoSave` and the picker watch it, so a theme taken from the store is adopted as already saved and not written back. `startup::attach_store(ctx, store)` registers a store created after `init`, and `startup::adopt_live_theme(ctx)` marks a theme you applied right after `init` (a migration, say) as the startup theme. `CachedStore::flush_within(timeout)` bounds the wait for queued writes when the app exits.

## Migrating from an app-local copy

- `theme::bootstrap(cc)` becomes `egui_theme_kit::init(cc, KitConfig::default().fonts(...))`. `bootstrap` and `bootstrap_context` remain as deprecated wrappers.
- App-specific fonts and icon faces move into a `FontConfig` (faces, monospace order, installers). `fonts::definitions(scale)` still builds the default stack and `fonts::definitions_with(scale, &config)` builds a configured one.
- Temp-data ids use the `egui_theme_kit.` prefix and the environment variables are `EGUI_THEME_KIT_*`; theme files written by an app-local copy still load.
- Widget class names changed with the prefix; use the `widget_theme::PRIMARY`, `DANGER`, `GHOST`, `PROMINENT` and `STOCK` constants rather than the strings.
- The data-table, dock and toast helpers are behind features; enable the ones you used.
- Implement `store::ThemeStore` once. `startup::ThemeStore` now is that trait; an `impl` of the two-method form moves to `startup::store_stub::ThemeStore` (deprecated) and goes through `KitConfig::legacy_store`; a database-backed store uses `CachedStore::open_lazy` and needs no readiness glue (see "Theme stores").
- Replace `persist::set_default_theme`, `persist::default_theme()` and `persist::is_embedded_default` with `KitConfig::default_theme`, `persist::default_theme_in(ctx)` and `persist::is_default_in(ctx, &theme)`; `resolve` and `resolve_with_store` have `_in(ctx, ...)` forms.
- An earlier release's eframe storage key goes into `KitConfig::legacy_storage_key`; `save` removes it once the theme is written.
- The picker window takes its title and id from `PickerOptions::title` and `PickerOptions::window_id`.
- An icon module with its own `Icon`, widgets and table generator moves onto `egui-icon-pack`; [its MIGRATION.md](crates/egui-icon-pack/MIGRATION.md) lists the API differences and the generator options that keep existing image keys. A local function that turns a pack icon into a kit `Icon` gives way to the `icon-pack` feature's `Icon::from`.

## Development

```sh
cargo test -p egui-theme-kit --all-targets
cargo test -p egui-theme-kit --all-targets --no-default-features
cargo test -p egui-theme-kit --all-targets --all-features
```

Use `--all-targets` with the `eframe` feature: eframe needs a windowing feature on Linux, which the dev-dependencies enable, so a bare `cargo check -p egui-theme-kit --lib` does not build outside an app that depends on eframe with its platform features. Without it the library checks on its own, also for Android:

```sh
cargo check -p egui-theme-kit --lib --no-default-features --features controls,picker,toast
cargo check -p egui-theme-kit --lib --no-default-features --features controls,picker,toast --target aarch64-linux-android
```

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option. Bundled and vendored components are listed in [THIRD_PARTY.md](THIRD_PARTY.md); the styling code is derived from the author's own application styling code.
