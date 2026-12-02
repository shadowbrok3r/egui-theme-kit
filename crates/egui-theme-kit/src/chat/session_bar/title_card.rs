//! The per-session title card.

use std::borrow::Cow;
use std::hash::Hash;

use egui::{
    Align, Align2, CursorIcon, Id, Key, Label, Layout, Margin, PointerButton, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, TextEdit, TextStyle, Ui, UiBuilder, WidgetInfo, pos2,
    text::CCursorRange, text::LayoutJob, vec2,
};

use super::app_bar::{LEVELS, THINKING, ViewSwitch, view_rows};
use super::chips::{chip_menu, chip_width, show_chip};
use super::layout::{
    BarLayout, RowPlan, RowWidths, fit_count, nav_steps, nav_text, row_plan, title_span,
};
use super::parts::{bar_button, button_caption, icon_button, target, touch};
use super::{
    BarButton, CardAction, ChromeAction, SessionBar, SessionBarAction, SessionBarResponse,
};
use crate::chat::icons::ChatIcons;
use crate::chat::palette::ChatPalette;
use crate::chat::surface::{SurfaceKind, surface_frame};
use crate::chat::types::{MessageNav, NavStep, SessionStatus};
use crate::controls::{
    MenuItem, Segment, StatusDot, Toggle, VLINE_W, callout, elided, kit, medium_font,
    menu_check_item, menu_item, menu_separator, popup_menu, segmented, segmented_width,
    semibold_font_sized, text_galley, toggle_width, vline, whole,
};

/// Narrowest centred title, in control heights, before it moves into the room between the groups.
const TITLE_MIN: f32 = 6.0;
/// Narrowest folded title, in control heights, a card kept to one row leaves before its chrome moves to a row above.
const ONE_ROW_TITLE_MIN: f32 = 3.0;
/// Gap between the status dot and its label.
const DOT_GAP: f32 = 2.0;
/// Horizontal padding inside the jump counter.
const COUNTER_PAD: f32 = 4.0;
/// Tallest the message picker grows.
const PICK_MAX_H: f32 = 280.0;
/// Height of the rule between the button and jump groups, as a share of the row.
const RULE_SHARE: f32 = 0.6;
/// Label of the jump group.
const NAV_LABEL: &str = "Your messages";

/// Rename draft, whether its edit has taken focus, and the session it belongs to.
type RenameDraft = (String, bool, u64);

/// Rects of the card's controls; a press on one never drags the card.
type Hot = Vec<Rect>;

impl<K: Clone + Hash, V: Clone + PartialEq> SessionBar<'_, K, V> {
    /// Draws the card; returns what its own controls reported, without the actions of its app chrome.
    pub fn show(self, ui: &mut Ui) -> Option<SessionBarAction<K>> {
        self.show_response(ui).action
    }

    /// Draws the card; returns its action, its chrome's action, how its background was used and its rect.
    pub fn show_response(self, ui: &mut Ui) -> SessionBarResponse<K, V> {
        let id = ui.make_persistent_id(self.id_salt);
        let (_, m) = kit(ui);
        let layout =
            BarLayout::for_width(ui.available_width(), m.control_h).at_most(self.max_layout);
        let mut hot = Hot::new();
        let (mut action, rect, background) = if self.drag_handle {
            let scope = UiBuilder::new()
                .scope_id(id.with("drag"))
                .sense(Sense::DRAG);
            let inner = ui.scope_builder(scope, |ui| self.card(ui, id, layout, &mut hot));
            let (action, rect) = inner.inner;
            (action, rect, Some(inner.response))
        } else {
            let (action, rect) = self.card(ui, id, layout, &mut hot);
            (action, rect, None)
        };
        let (drag_started, clicked) =
            background.map_or((false, false), |bg| background_use(ui, id, &bg, &hot));
        if let Some(error) = self.error.as_deref()
            && error_callout(ui, id, error)
        {
            action = action.or(Some(SessionBarAction::DismissError.into()));
        }
        let (action, chrome) = match action {
            Some(CardAction::Card(action)) => (Some(action), None),
            Some(CardAction::Chrome(chrome)) => (None, Some(chrome)),
            None => (None, None),
        };
        SessionBarResponse {
            action,
            chrome,
            drag_started,
            clicked,
            rect,
        }
    }

    /// The card surface and its rows; returns the action and the card's rect.
    fn card(
        &self,
        ui: &mut Ui,
        id: Id,
        layout: BarLayout,
        hot: &mut Hot,
    ) -> (Option<CardAction<K, V>>, Rect) {
        let (_, m) = kit(ui);
        let margin = Margin::symmetric(m.pad.x as i8, m.gap.y as i8);
        let inner = surface_frame(ui, id, SurfaceKind::SessionCard, margin, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = (m.gap.y / 2.0).round();
            self.rows(ui, id, layout, hot)
        });
        (inner.inner, inner.response.rect)
    }

    fn rows(
        &self,
        ui: &mut Ui,
        id: Id,
        layout: BarLayout,
        hot: &mut Hot,
    ) -> Option<CardAction<K, V>> {
        let (_, m) = kit(ui);
        let chrome = self.has_chrome();
        let mut widths = self.row_widths(ui, layout);
        let plan = if chrome {
            widths.status_label = self.held_status(ui, id, widths.status_label);
            let split_min = if self.one_row {
                ONE_ROW_TITLE_MIN
            } else {
                TITLE_MIN
            };
            row_plan(
                layout,
                ui.available_width(),
                &widths,
                TITLE_MIN * m.control_h,
                split_min * m.control_h,
            )
        } else {
            RowPlan::defaults(layout)
        };
        let mut action = None;
        if plan.split {
            let (_, row) = ui.allocate_space(vec2(ui.available_width(), target(ui)));
            let (_, lead) = self.lead_group(ui, id, row, &plan, &widths, hot);
            let mut child = right_child(ui, id.with("right"), row, widths.spacing);
            let controls = self.controls(&mut child, id, layout, &plan, &widths, hot);
            action = lead.or(controls);
        }
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), target(ui)));
        let mut status_x = row.left();
        if chrome && !plan.split {
            let (right, lead) = self.lead_group(ui, id, row, &plan, &widths, hot);
            action = action.or(lead);
            if let Some(right) = right {
                status_x = right + widths.gap;
            }
        }
        let status_right = self.status_group(ui, id, row, status_x, plan.status_label);
        let left_w = if chrome {
            status_x - row.left()
                + if plan.status_label {
                    widths.status_label
                } else {
                    widths.status
                }
        } else {
            status_right - row.left()
        };
        let (right_w, right) = self.right_group(ui, id, row, layout, &plan, &widths, hot);
        action = action.or(right);
        let span = title_span(
            row.x_range(),
            left_w,
            right_w,
            m.gap.x,
            TITLE_MIN * m.control_h,
        );
        let subtitle = self.subtitle_line(ui, layout);
        let title_rect = Rect::from_x_y_ranges(span, row.y_range());
        let renamed = self.title(ui, id, title_rect, layout, subtitle.is_some(), hot);
        action = action.or(renamed.map(|name| SessionBarAction::Rename(name).into()));
        if let Some(subtitle) = subtitle {
            let tapped = ui
                .data(|d| d.get_temp::<bool>(id.with("subtitle")))
                .unwrap_or(false);
            if !layout.compact() || tapped {
                subtitle_row(ui, id, &subtitle, layout == BarLayout::Full);
            }
        }
        if !layout.folds() && !self.chips.is_empty() {
            let chips = self.chip_row(ui, id, hot);
            action = action.or(chips);
        }
        action
    }

    fn status_text(&self) -> &str {
        self.status_label.as_deref().unwrap_or(self.status.label())
    }

    fn dot(&self, p: &ChatPalette) -> StatusDot<'static> {
        StatusDot::new(self.status.tone().color(p)).pulse(self.status == SessionStatus::Working)
    }

    /// Widths of the title row's parts at `layout`.
    pub(super) fn row_widths(&self, ui: &Ui, layout: BarLayout) -> RowWidths {
        let (_, m) = kit(ui);
        let p = ChatPalette::of(ui);
        let side = target(ui);
        let spacing = (m.gap.x / 4.0).round();
        let gap = m.gap.x;
        let buttons = |n: usize| {
            if n == 0 {
                0.0
            } else {
                n as f32 * side + (n - 1) as f32 * spacing
            }
        };
        let dot = self.dot(&p).side();
        let (nav, nav_label) = match self.nav {
            Some(nav) => (
                2.0 * side + counter_width(ui, nav) + 2.0 * spacing,
                whole(
                    text_galley(ui, NAV_LABEL, TextStyle::Small.resolve(ui.style()))
                        .size()
                        .x,
                ),
            ),
            None => (0.0, 0.0),
        };
        let toggle = self.thinking.map_or(0.0, |_| toggle_width(ui, THINKING));
        let detail = self.detail.map_or(0.0, |_| {
            segmented_width(ui, &LEVELS.map(|(v, label)| Segment::new(v, label)))
        });
        let view_group = if toggle > 0.0 && detail > 0.0 {
            toggle + gap + detail
        } else {
            toggle + detail
        };
        RowWidths {
            spacing,
            gap,
            leading: buttons(self.leading.len()),
            view: self.view.as_ref().map_or(0.0, |v| v.width(ui, false)),
            view_slim: self.view.as_ref().map_or(0.0, |v| v.width(ui, true)),
            status: dot,
            status_label: dot + DOT_GAP + reserved_width(ui, self.status_text()),
            nav,
            nav_label,
            rule: VLINE_W,
            buttons: buttons(self.buttons.len()),
            trailing: buttons(self.trailing.len()),
            view_group,
            more: side,
            close: if self.close.is_some() { side } else { 0.0 },
            more_always: layout.folds() && (!self.chips.is_empty() || self.renamable),
        }
    }

    /// `width` raised to the widest this card reserved for its status since its session or status font last changed.
    pub(super) fn held_status(&self, ui: &Ui, id: Id, width: f32) -> f32 {
        let font = TextStyle::Small.resolve(ui.style());
        let owner = owner_of(self.session, &self.title);
        let ppp = ui.ctx().pixels_per_point().to_bits();
        let key = egui::util::hash((owner, font, ppp));
        let slot = id.with(("status_width", self.status));
        let held = ui
            .data(|d| d.get_temp::<(u64, f32)>(slot))
            .filter(|(k, _)| *k == key)
            .map_or(width, |(_, w)| w.max(width));
        ui.data_mut(|d| d.insert_temp(slot, (key, held)));
        held
    }

    /// The subtitle row's text: the subtitle, led by the status label when [`SessionBar::status_in_subtitle`] applies.
    fn subtitle_line(&self, ui: &Ui, layout: BarLayout) -> Option<Cow<'_, str>> {
        let subtitle = self.subtitle.as_deref().filter(|s| !s.is_empty());
        let status = layout.compact() && self.status_in_subtitle.unwrap_or_else(|| touch(ui));
        match (status, subtitle) {
            (true, Some(subtitle)) => Some(Cow::Owned(format!(
                "{} \u{b7} {subtitle}",
                self.status_text()
            ))),
            (true, None) => Some(Cow::Borrowed(self.status_text())),
            (false, subtitle) => subtitle.map(Cow::Borrowed),
        }
    }

    /// Paints the status dot, and the label when `labelled`, from `left` in `row`; returns their right edge.
    fn status_group(&self, ui: &mut Ui, id: Id, row: Rect, left: f32, labelled: bool) -> f32 {
        let p = ChatPalette::of(ui);
        let label = self.status_text();
        let dot = self.dot(&p);
        let side = dot.side();
        let cy = row.center().y;
        dot.paint(ui, pos2(left + side / 2.0, cy));
        let mut right = left + side;
        if labelled {
            let galley = text_galley(ui, label, TextStyle::Small.resolve(ui.style()));
            let pos = pos2(right + DOT_GAP, (cy - galley.size().y / 2.0).round());
            right = pos.x + galley.size().x;
            ui.painter().galley(pos, galley, p.text_dim);
        }
        let hit = Rect::from_min_max(pos2(left, row.top()), pos2(right, row.bottom()));
        let response = ui.interact(hit, id.with("status"), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, label));
        if !labelled {
            response.on_hover_text(label);
        }
        right
    }

    /// Leading buttons and the view menu from the left of `row`; returns their right edge, if any, and the action.
    fn lead_group(
        &self,
        ui: &mut Ui,
        id: Id,
        row: Rect,
        plan: &RowPlan,
        widths: &RowWidths,
        hot: &mut Hot,
    ) -> (Option<f32>, Option<CardAction<K, V>>) {
        let side = target(ui);
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(id.with("left")),
        );
        child.spacing_mut().item_spacing.x = widths.spacing;
        let mut action = None;
        let mut right = None;
        for (i, button) in self.leading.iter().enumerate() {
            let response = bar_button(&mut child, id.with(("lead", i)), button, side);
            hot.push(response.rect);
            right = Some(response.rect.right());
            if response.clicked() {
                action = action.or(Some(SessionBarAction::Button(button.id.clone()).into()));
            }
        }
        if let Some(view) = &self.view {
            if right.is_some() {
                child.add_space(widths.gap - widths.spacing);
            }
            let (picked, rect) = view.show_in(&mut child, id.with("view"), !plan.view_label);
            hot.push(rect);
            right = Some(rect.right());
            action = action.or(picked.map(|view| ChromeAction::View(view).into()));
        }
        (right, action)
    }

    /// The right group of the title row; returns its width and the action.
    #[expect(clippy::too_many_arguments)]
    fn right_group(
        &self,
        ui: &mut Ui,
        id: Id,
        row: Rect,
        layout: BarLayout,
        plan: &RowPlan,
        widths: &RowWidths,
        hot: &mut Hot,
    ) -> (f32, Option<CardAction<K, V>>) {
        let side = target(ui);
        if plan.split {
            let mut child = right_child(ui, id.with("nav_row"), row, widths.spacing);
            let action = self.nav_part(&mut child, id, plan, side, hot);
            return (child.min_rect().width(), action);
        }
        let mut child = right_child(ui, id.with("right"), row, widths.spacing);
        let controls = widths.controls_w(plan) > 0.0;
        if !self.has_chrome() {
            let action = self.nav_part(&mut child, id, plan, side, hot);
            if self.nav.is_some() && controls {
                vline(&mut child, (side * RULE_SHARE).round());
            }
            let picked = self.controls(&mut child, id, layout, plan, widths, hot);
            return (child.min_rect().width(), action.or(picked));
        }
        let mut action = self.controls(&mut child, id, layout, plan, widths, hot);
        if self.nav.is_some() && controls {
            vline(&mut child, (side * RULE_SHARE).round());
        }
        action = action.or(self.nav_part(&mut child, id, plan, side, hot));
        let drawn = controls || self.nav.is_some();
        if plan.view_group {
            let switch = self.view_group(&mut child, id, widths, drawn, hot);
            action = action.or(switch.map(switch_action));
        }
        (child.min_rect().width(), action)
    }

    /// The jump group, labelled as `plan` says.
    fn nav_part(
        &self,
        ui: &mut Ui,
        id: Id,
        plan: &RowPlan,
        side: f32,
        hot: &mut Hot,
    ) -> Option<CardAction<K, V>> {
        let nav = self.nav?;
        nav_group(ui, id, nav, plan.nav_label, side, hot)
            .map(|step| SessionBarAction::Nav(step).into())
    }

    /// Close, More, trailing and session buttons, laid out right to left.
    fn controls(
        &self,
        ui: &mut Ui,
        id: Id,
        layout: BarLayout,
        plan: &RowPlan,
        widths: &RowWidths,
        hot: &mut Hot,
    ) -> Option<CardAction<K, V>> {
        let side = target(ui);
        let icons = ChatIcons::get(ui.ctx());
        let mut action = None;
        if let Some(tip) = self.close.as_deref() {
            let close = icon_button(ui, id.with("close"), icons.close, side, false, tip, true);
            hot.push(close.rect);
            if close.clicked() {
                action = Some(ChromeAction::Close.into());
            }
        }
        if widths.shows_more(plan) {
            let more = icon_button(ui, id.with("more"), icons.more, side, false, "More", true);
            hot.push(more.rect);
            let picked =
                popup_menu(&more, false, |ui| self.overflow(ui, id, layout, plan)).flatten();
            action = action.or(picked);
        }
        action = action.or(buttons_rtl(ui, id, "trail", self.trailing, side, hot));
        if plan.buttons {
            action = action.or(buttons_rtl(ui, id, "button", self.buttons, side, hot));
        }
        action
    }

    /// The detail and Thinking switches inline, after a gap when `after` other parts.
    fn view_group(
        &self,
        ui: &mut Ui,
        id: Id,
        widths: &RowWidths,
        after: bool,
        hot: &mut Hot,
    ) -> Option<ViewSwitch> {
        let mut switch = None;
        let mut after = after;
        if let Some(on) = self.thinking {
            if after {
                ui.add_space(widths.gap - widths.spacing);
            }
            let mut on = on;
            let toggle = ui
                .scope_builder(UiBuilder::new().scope_id(id.with("thinking")), |ui| {
                    Toggle::new(&mut on, THINKING).label_left(true).show(ui)
                })
                .inner;
            hot.push(toggle.rect);
            if toggle.changed() {
                switch = Some(ViewSwitch::Thinking(on));
            }
            after = true;
        }
        if let Some(level) = self.detail {
            if after {
                ui.add_space(widths.gap - widths.spacing);
            }
            let mut level = level;
            let segments = LEVELS.map(|(v, label)| Segment::new(v, label));
            let picked = ui
                .scope_builder(UiBuilder::new().scope_id(id.with("detail")), |ui| {
                    segmented(ui, &mut level, &segments)
                })
                .inner;
            hot.push(picked.rect);
            if picked.changed() {
                switch = switch.or(Some(ViewSwitch::Detail(level)));
            }
        }
        switch
    }

    /// Paints the title centred in `rect`, or the rename field while editing; returns a committed name.
    fn title(
        &self,
        ui: &mut Ui,
        id: Id,
        rect: Rect,
        layout: BarLayout,
        has_subtitle: bool,
        hot: &mut Hot,
    ) -> Option<String> {
        let owner = owner_of(self.session, &self.title);
        match ui.data(|d| d.get_temp::<RenameDraft>(rename_id(id))) {
            Some(draft) if draft.2 == owner => {
                hot.push(rect);
                return self.rename_field(ui, id, rect, draft);
            }
            Some(_) => ui.data_mut(|d| d.remove::<RenameDraft>(rename_id(id))),
            None => {}
        }
        let p = ChatPalette::of(ui);
        let size = TextStyle::Body.resolve(ui.style()).size;
        let galley = elided(ui, &self.title, semibold_font_sized(ui, size), rect.width());
        let cut = galley.elided;
        let pos = (rect.center() - galley.size() / 2.0).round();
        let hit = Rect::from_min_size(pos, galley.size());
        ui.painter().galley(pos, galley, p.card_text);
        let taps = layout.compact() && has_subtitle;
        let sense = if self.renamable || taps {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(hit, id.with("title"), sense);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &*self.title));
        if taps && response.clicked() {
            let key = id.with("subtitle");
            ui.data_mut(|d| {
                let shown = d.get_temp::<bool>(key).unwrap_or(false);
                d.insert_temp(key, !shown);
            });
        }
        if self.renamable && response.double_clicked() {
            start_rename(ui, id, &self.title, owner);
        }
        if cut {
            response.on_hover_text(&*self.title);
        }
        None
    }

    /// The rename field in `rect`; returns the new name when it is committed and differs.
    fn rename_field(&self, ui: &mut Ui, id: Id, rect: Rect, draft: RenameDraft) -> Option<String> {
        let (mut text, focused_once, owner) = draft;
        let edit_id = id.with("rename_edit");
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(id.with("rename_ui")),
        );
        let output = TextEdit::singleline(&mut text)
            .id(edit_id)
            .font(TextStyle::Body)
            .align(Align2::CENTER_CENTER)
            .desired_width(rect.width())
            .show(&mut child);
        let response = output.response;
        if !focused_once {
            response.request_focus();
            let mut state = output.state;
            state
                .cursor
                .set_char_range(Some(CCursorRange::select_all_str(&text)));
            state.store(ui.ctx(), edit_id);
            ui.data_mut(|d| d.insert_temp(rename_id(id), (text, true, owner)));
            return None;
        }
        let escaped = ui.input(|i| i.key_pressed(Key::Escape));
        if !escaped && !response.lost_focus() {
            ui.data_mut(|d| d.insert_temp(rename_id(id), (text, true, owner)));
            return None;
        }
        ui.data_mut(|d| d.remove::<RenameDraft>(rename_id(id)));
        let name = text.trim();
        (!escaped && !name.is_empty() && name != self.title.as_ref()).then(|| name.to_owned())
    }

    /// The overflow menu: rename, folded chips, folded buttons and the folded view switches.
    fn overflow(
        &self,
        ui: &mut Ui,
        id: Id,
        layout: BarLayout,
        plan: &RowPlan,
    ) -> Option<CardAction<K, V>> {
        let mut action = None;
        let mut above = false;
        if self.renamable {
            if menu_item(ui, None, "Rename").clicked() {
                start_rename(ui, id, &self.title, owner_of(self.session, &self.title));
            }
            above = true;
        }
        if layout.folds() && !self.chips.is_empty() {
            if above {
                menu_separator(ui);
            }
            for chip in self.chips {
                action = action.or(chip_menu(ui, chip).map(Into::into));
            }
            above = true;
        }
        if !plan.buttons && !self.buttons.is_empty() {
            if above {
                menu_separator(ui);
            }
            for button in self.buttons {
                let caption = button_caption(button);
                let clicked = MenuItem::new(&caption)
                    .icon(button.icon)
                    .checked(button.selected)
                    .enabled(button.enabled)
                    .show(ui)
                    .clicked();
                if clicked {
                    action = action.or(Some(SessionBarAction::Button(button.id.clone()).into()));
                }
            }
            above = true;
        }
        if !plan.view_group && (self.detail.is_some() || self.thinking.is_some()) {
            if above {
                menu_separator(ui);
            }
            let switch = view_rows(ui, self.detail, self.thinking);
            action = action.or(switch.map(switch_action));
        }
        action
    }

    /// One centred row of chips; those that do not fit open from a more button.
    fn chip_row(&self, ui: &mut Ui, id: Id, hot: &mut Hot) -> Option<CardAction<K, V>> {
        let (_, m) = kit(ui);
        let side = target(ui);
        let gap = (m.gap.x * 0.75).round();
        let widths: Vec<f32> = self.chips.iter().map(|c| chip_width(ui, c)).collect();
        let avail = ui.available_width();
        let shown = fit_count(&widths, gap, avail, side);
        let rest = shown < self.chips.len();
        let used = widths[..shown].iter().sum::<f32>()
            + gap * shown.saturating_sub(1) as f32
            + if rest { gap + side } else { 0.0 };
        let (_, row) = ui.allocate_space(vec2(avail, side));
        let left = (row.center().x - used / 2.0).max(row.left()).round();
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(pos2(left, row.top()), row.max))
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(id.with("chips")),
        );
        child.spacing_mut().item_spacing.x = gap;
        let mut action = None;
        for (i, chip) in self.chips[..shown].iter().enumerate() {
            let (picked, rect) = show_chip(&mut child, id.with(("chip", i)), chip);
            hot.push(rect);
            action = action.or(picked.map(Into::into));
        }
        if rest {
            let icons = ChatIcons::get(ui.ctx());
            let more = icon_button(
                &mut child,
                id.with("more_chips"),
                icons.more,
                side,
                false,
                "More options",
                true,
            );
            hot.push(more.rect);
            let picked = popup_menu(&more, false, |ui| {
                let mut picked = None;
                for chip in &self.chips[shown..] {
                    picked = picked.or(chip_menu(ui, chip).map(Into::into));
                }
                picked
            })
            .flatten();
            action = action.or(picked);
        }
        action
    }
}

/// The action a switch change reports.
fn switch_action<K, V>(switch: ViewSwitch) -> CardAction<K, V> {
    match switch {
        ViewSwitch::Detail(level) => ChromeAction::Detail(level).into(),
        ViewSwitch::Thinking(on) => ChromeAction::Thinking(on).into(),
    }
}

/// A child over `row` laid out right to left with `spacing` between its parts.
fn right_child(ui: &mut Ui, salt: Id, row: Rect, spacing: f32) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(row)
            .layout(Layout::right_to_left(Align::Center))
            .id_salt(salt),
    );
    child.spacing_mut().item_spacing.x = spacing;
    child
}

/// `buttons` laid out right to left under `(kind, i)` ids; returns the clicked one's action.
fn buttons_rtl<K: Clone, V>(
    ui: &mut Ui,
    id: Id,
    kind: &str,
    buttons: &[BarButton<'_, K>],
    side: f32,
    hot: &mut Hot,
) -> Option<CardAction<K, V>> {
    let mut action = None;
    for (i, button) in buttons.iter().enumerate().rev() {
        let response = bar_button(ui, id.with((kind, i)), button, side);
        hot.push(response.rect);
        if response.clicked() {
            action = action.or(Some(SessionBarAction::Button(button.id.clone()).into()));
        }
    }
    action
}

/// Reports a drag that began on the card's background outside `hot`, once per press, and a still click there clear of every control.
pub(super) fn background_use(ui: &Ui, id: Id, background: &Response, hot: &[Rect]) -> (bool, bool) {
    let radius = ui.style().interaction.interact_radius;
    let on = |p: Option<Pos2>, margin: f32| {
        p.is_some_and(|p| hot.iter().any(|r| r.expand(margin).contains(p)))
    };
    let max_click = ui.ctx().options(|o| o.input_options.max_click_dist);
    let (origin, moved, hover, click) = ui.input(|i| {
        let p = &i.pointer;
        let moved = p.total_drag_delta().is_some_and(|d| d.length() > max_click);
        let click = p.button_clicked(PointerButton::Primary);
        (p.press_origin(), moved, p.hover_pos(), click)
    });
    let sent_id = id.with("drag_sent");
    let dragging = background.dragged_by(PointerButton::Primary);
    let sent = dragging && ui.data(|d| d.get_temp::<bool>(sent_id)).unwrap_or(false);
    let started = dragging && !sent && moved && !on(origin, 0.0);
    if started {
        ui.data_mut(|d| d.insert_temp(sent_id, true));
    } else if !dragging {
        ui.data_mut(|d| d.remove::<bool>(sent_id));
    }
    if sent || started {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if background.hovered() && !on(hover, radius) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let clicked =
        click && background.drag_stopped() && !on(background.interact_pointer_pos(), radius);
    (started, clicked)
}

/// Width of `label` in the status font, at least as wide as [`held_digits`] makes it with the font's widest digit.
pub(super) fn reserved_width(ui: &Ui, label: &str) -> f32 {
    let font = TextStyle::Small.resolve(ui.style());
    let width = |text: &str| text_galley(ui, text, font.clone()).size().x;
    let actual = width(label);
    if !label.chars().any(|c| c.is_ascii_digit()) {
        return actual;
    }
    let widest = ('0'..='9')
        .map(|d| (width(&d.to_string()), d))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or('0', |(_, d)| d);
    actual.max(width(&held_digits(label, widest)))
}

/// `label` with every digit turned to `digit` and every run of digits at least two long.
pub(super) fn held_digits(label: &str, digit: char) -> String {
    let mut out = String::with_capacity(label.len() + 2);
    let mut run = 0;
    for c in label.chars() {
        if c.is_ascii_digit() {
            out.push(digit);
            run += 1;
            continue;
        }
        if run == 1 {
            out.push(digit);
        }
        run = 0;
        out.push(c);
    }
    if run == 1 {
        out.push(digit);
    }
    out
}

fn rename_id(id: Id) -> Id {
    id.with("rename")
}

/// The session hash, else the title's hash.
pub(super) fn owner_of(session: Option<u64>, title: &str) -> u64 {
    session.unwrap_or_else(|| egui::util::hash(title))
}

pub(super) fn start_rename(ui: &Ui, id: Id, title: &str, owner: u64) {
    ui.data_mut(|d| d.insert_temp(rename_id(id), (title.to_owned(), false, owner)));
}

/// Subtitle centred under the title: wrapped, or cut to one line.
fn subtitle_row(ui: &mut Ui, id: Id, subtitle: &str, wrap: bool) {
    let p = ChatPalette::of(ui);
    let font = TextStyle::Small.resolve(ui.style());
    let width = ui.available_width();
    if wrap {
        let mut job = LayoutJob::simple(subtitle.to_owned(), font, p.text_dim, width);
        job.halign = Align::Center;
        let galley = ui.painter().layout_job(job);
        let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
        ui.painter().galley(rect.center_top(), galley, p.text_dim);
        return;
    }
    let galley = elided(ui, subtitle, font, width);
    let cut = galley.elided;
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
    let pos = pos2(
        (rect.center().x - galley.size().x / 2.0).round(),
        rect.top(),
    );
    let hit = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, p.text_dim);
    if cut {
        ui.interact(hit, id.with("subtitle_hover"), Sense::hover())
            .on_hover_text(subtitle);
    }
}

/// The jump group, laid out right to left; returns the step the user took.
fn nav_group(
    ui: &mut Ui,
    id: Id,
    nav: MessageNav,
    labelled: bool,
    side: f32,
    hot: &mut Hot,
) -> Option<NavStep> {
    let p = ChatPalette::of(ui);
    let icons = ChatIcons::get(ui.ctx());
    let (prev_ok, next_ok) = nav_steps(nav);
    let mut step = None;
    let next = icon_button(
        ui,
        id.with("nav_next"),
        icons.chevron_down,
        side,
        false,
        "Next of your messages",
        next_ok,
    );
    hot.push(next.rect);
    if next.clicked() {
        step = Some(NavStep::Next);
    }
    if let Some(i) = counter(ui, id, nav, side, hot) {
        step = step.or(Some(NavStep::Pick(i)));
    }
    let prev = icon_button(
        ui,
        id.with("nav_prev"),
        icons.chevron_up,
        side,
        false,
        "Previous of your messages",
        prev_ok,
    );
    hot.push(prev.rect);
    if prev.clicked() {
        step = step.or(Some(NavStep::Prev));
    }
    if labelled {
        let galley = text_galley(ui, NAV_LABEL, TextStyle::Small.resolve(ui.style()));
        let (_, rect) = ui.allocate_space(vec2(whole(galley.size().x), side));
        let pos = pos2(
            rect.left(),
            (rect.center().y - galley.size().y / 2.0).round(),
        );
        ui.painter().galley(pos, galley, p.text_dim);
    }
    step
}

/// Width of the `n/N` counter, wide enough for every message number.
fn counter_width(ui: &Ui, nav: MessageNav) -> f32 {
    let font = medium_font(ui, TextStyle::Small);
    let text = text_galley(ui, &nav_text(nav), font.clone()).size().x;
    let widest = nav_text(MessageNav::new(
        Some(nav.total.saturating_sub(1)),
        nav.total,
    ));
    let reserve = text_galley(ui, &widest, font).size().x;
    whole(text.max(reserve) + 2.0 * COUNTER_PAD)
}

/// The `n/N` counter; clicking it lists the messages to pick from.
fn counter(ui: &mut Ui, id: Id, nav: MessageNav, side: f32, hot: &mut Hot) -> Option<usize> {
    let (t, m) = kit(ui);
    let p = ChatPalette::of(ui);
    let text = nav_text(nav);
    let galley = text_galley(ui, &text, medium_font(ui, TextStyle::Small));
    let (_, rect) = ui.allocate_space(vec2(counter_width(ui, nav), side));
    hot.push(rect);
    let sense = if nav.total > 0 {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id.with("nav_count"), sense);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, nav.total > 0, &text));
    if ui.is_rect_visible(rect) {
        if response.hovered() && nav.total > 0 {
            ui.painter().rect_filled(rect, t.radius_sm, t.hover);
        }
        let pos = (rect.center() - galley.size() / 2.0).round();
        ui.painter().galley(pos, galley, p.text_dim);
    }
    let row_h = m.row_h;
    popup_menu(&response, false, |ui| {
        let mut picked = None;
        ScrollArea::vertical()
            .max_height(PICK_MAX_H)
            .id_salt(id.with("nav_pick"))
            .show_rows(ui, row_h, nav.total, |ui, rows| {
                for row in rows {
                    let i = nav.total - 1 - row;
                    let label = format!("Message {} of {}", i + 1, nav.total);
                    if menu_check_item(ui, None, &label, nav.current == Some(i)).clicked() {
                        picked = Some(i);
                    }
                }
            });
        picked
    })
    .flatten()
}

/// The error callout under the card; returns whether it was dismissed.
fn error_callout(ui: &mut Ui, id: Id, error: &str) -> bool {
    let (_, m) = kit(ui);
    let p = ChatPalette::of(ui);
    let icons = ChatIcons::get(ui.ctx());
    let side = target(ui);
    ui.add_space(m.gap.y / 2.0);
    callout(ui, p.error, icons.error, |ui| {
        ui.horizontal_top(|ui| {
            let w = (ui.available_width() - side - m.gap.x).max(0.0);
            ui.allocate_ui(vec2(w, 0.0), |ui| {
                ui.add(Label::new(RichText::new(error).color(p.text)).wrap());
            });
            icon_button(
                ui,
                id.with("dismiss"),
                icons.close,
                side,
                false,
                "Dismiss",
                true,
            )
            .clicked()
        })
        .inner
    })
}
