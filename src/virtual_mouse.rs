//! Clean-room on-screen virtual trackpad / mouse overlay for touch devices.
//!
//! Supports:
//! - Floating resizable touchpad panel and full-screen trackpad overlay mode
//! - Edge-docked restore pill when collapsed
//! - Configurable cursor sensitivity, scroll speed, opacity, tap-to-click,
//!   double-tap-and-drag, two-finger right-click, and natural scroll
//! - Safe `release_all` cleanup on focus loss, suppression, or playtest stop
//! - Never teleports a physical hardware mouse during right-button drags

use std::collections::HashMap;
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, Context, CornerRadius, Event, FontId, Id, LayerId, Modifiers, Order, Pos2,
    PointerButton, RawInput, Rect, Sense, Stroke, StrokeKind, TouchPhase, Vec2,
};
use rostudio_core::rostudio_settings as rs;
use rostudio_engine::touch_input::Zones;

const DEFAULT_PAD_SIZE: Vec2 = Vec2::new(260.0, 176.0);
const MIN_PAD_SIZE: Vec2 = Vec2::new(160.0, 120.0);
const MAX_PAD_SIZE: Vec2 = Vec2::new(560.0, 420.0);
const HEADER_HEIGHT: f32 = 26.0;
const BUTTON_BAR_HEIGHT: f32 = 30.0;
const PILL_SIZE: Vec2 = Vec2::new(40.0, 40.0);
const TAP_MAX_DURATION: Duration = Duration::from_millis(220);
const TAP_MAX_DISTANCE: f32 = 12.0;
const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(320);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PadMode {
    Floating,
    FullScreen,
    Collapsed,
}

#[derive(Clone, Copy, Debug)]
struct TrackedFinger {
    start_pos: Pos2,
    last_pos: Pos2,
    start_time: Instant,
    moved: bool,
}

/// On-screen virtual trackpad and pointer cursor overlay.
pub struct VirtualMousePad {
    /// Saved top-left position of the floating pad (persisted by `layout_store`).
    pub pos: Option<Pos2>,
    /// Saved dimensions of the floating pad (persisted by `layout_store`).
    pub size: Option<Vec2>,

    mode: PadMode,
    cursor: Pos2,
    cursor_initialized: bool,
    active_rect: Option<Rect>,
    surface_rect: Option<Rect>,
    pill_rect: Option<Rect>,

    fingers: HashMap<u64, TrackedFinger>,
    left_down: bool,
    middle_down: bool,
    right_down: bool,
    drag_locked_left: bool,

    last_tap_at: Option<Instant>,
    last_tap_pos: Option<Pos2>,
    two_finger_start: Option<Instant>,
    two_finger_moved: bool,

    pending_clicks: Vec<(PointerButton, bool)>,
    pending_scroll: Vec2,
    was_playing: bool,
}

impl Default for VirtualMousePad {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualMousePad {
    pub fn new() -> Self {
        Self {
            pos: None,
            size: None,
            mode: PadMode::Floating,
            cursor: Pos2::new(240.0, 180.0),
            cursor_initialized: false,
            active_rect: None,
            surface_rect: None,
            pill_rect: None,
            fingers: HashMap::new(),
            left_down: false,
            middle_down: false,
            right_down: false,
            drag_locked_left: false,
            last_tap_at: None,
            last_tap_pos: None,
            two_finger_start: None,
            two_finger_moved: false,
            pending_clicks: Vec::new(),
            pending_scroll: Vec2::ZERO,
            was_playing: false,
        }
    }

    /// Returns true while at least one touch finger is actively tracked by the pad.
    pub fn has_active_touch(&self) -> bool {
        !self.fingers.is_empty()
    }

    /// Returns the currently interactive screen rectangle occupied by the overlay.
    pub fn active_rect(&self) -> Option<Rect> {
        self.active_rect
    }

    /// Releases any held virtual mouse buttons and clears active touch gestures.
    /// Called on focus loss, keyboard/modal suppression, or playtest stop.
    pub fn release_all(&mut self, raw: &mut RawInput) {
        self.fingers.clear();
        self.two_finger_start = None;
        self.two_finger_moved = false;
        self.drag_locked_left = false;
        self.pending_clicks.clear();
        self.pending_scroll = Vec2::ZERO;

        let buttons = [
            (PointerButton::Primary, &mut self.left_down),
            (PointerButton::Middle, &mut self.middle_down),
            (PointerButton::Secondary, &mut self.right_down),
        ];
        for (btn, state) in buttons {
            if *state {
                *state = false;
                raw.events.push(Event::PointerButton {
                    pos: self.cursor,
                    button: btn,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
            }
        }
    }

    /// Processes raw touch events before `egui` consumes them, translating
    /// trackpad gestures into synthetic pointer events while preserving physical
    /// hardware mouse coordinates untouched.
    pub fn process_touches(
        &mut self,
        ctx: &Context,
        raw: &mut RawInput,
        zones: &Zones,
        suppress: bool,
    ) {
        let enabled = rs::virtual_mouse_enabled();
        let focus_lost = raw
            .events
            .iter()
            .any(|ev| matches!(ev, Event::WindowFocused(false)));
        let playtest_stopped = self.was_playing && !zones.playing;
        self.was_playing = zones.playing;

        if !enabled || suppress || focus_lost || playtest_stopped {
            self.release_all(raw);
            return;
        }

        let screen = ctx.content_rect();
        if !self.cursor_initialized && screen.is_positive() {
            self.cursor = screen.center();
            self.cursor_initialized = true;
        }

        let Some(hit_rect) = self.trackpad_hit_rect(screen) else {
            return;
        };

        let sensitivity = rs::virtual_mouse_sensitivity().clamp(0.2, 4.0);
        let scroll_speed = rs::virtual_mouse_scroll_speed().clamp(0.2, 4.0);
        let tap_click = rs::virtual_mouse_tap_click();
        let double_tap_drag = rs::virtual_mouse_double_tap_drag();
        let two_finger_rmb = rs::virtual_mouse_two_finger_rmb();
        let natural_scroll = rs::virtual_mouse_natural_scroll();

        let now = Instant::now();
        let mut emitted_events: Vec<Event> = Vec::new();
        let mut kept_events: Vec<Event> = Vec::with_capacity(raw.events.len());
        let mut cursor_moved = false;

        // Flush any button actions triggered by the pad's UI buttons on the prior frame.
        for (btn, pressed) in self.pending_clicks.drain(..) {
            match btn {
                PointerButton::Primary => self.left_down = pressed,
                PointerButton::Middle => self.middle_down = pressed,
                PointerButton::Secondary => self.right_down = pressed,
                _ => {}
            }
            emitted_events.push(Event::PointerButton {
                pos: self.cursor,
                button: btn,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        if self.pending_scroll != Vec2::ZERO {
            emitted_events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: self.pending_scroll,
                modifiers: Modifiers::NONE,
                phase: TouchPhase::Move,
            });
            self.pending_scroll = Vec2::ZERO;
        }

        for ev in raw.events.drain(..) {
            match ev {
                Event::Touch {
                    id,
                    phase,
                    pos,
                    ..
                } => {
                    let already_owned = self.fingers.contains_key(&id.0);
                    let starts_inside = phase == TouchPhase::Start && hit_rect.contains(pos);

                    if !already_owned && !starts_inside {
                        kept_events.push(ev);
                        continue;
                    }

                    match phase {
                        TouchPhase::Start => {
                            let is_double_tap = double_tap_drag
                                && self.fingers.is_empty()
                                && self.last_tap_at.is_some_and(|t| now.duration_since(t) <= DOUBLE_TAP_WINDOW)
                                && self.last_tap_pos.is_some_and(|p| p.distance(pos) <= TAP_MAX_DISTANCE * 2.5);

                            self.fingers.insert(
                                id.0,
                                TrackedFinger {
                                    start_pos: pos,
                                    last_pos: pos,
                                    start_time: now,
                                    moved: false,
                                },
                            );

                            if is_double_tap && !self.left_down {
                                self.left_down = true;
                                self.drag_locked_left = true;
                                self.last_tap_at = None;
                                emitted_events.push(Event::PointerButton {
                                    pos: self.cursor,
                                    button: PointerButton::Primary,
                                    pressed: true,
                                    modifiers: Modifiers::NONE,
                                });
                            }

                            if self.fingers.len() == 2 {
                                self.two_finger_start = Some(now);
                                self.two_finger_moved = false;
                            }
                        }
                        TouchPhase::Move => {
                            let delta = if let Some(f) = self.fingers.get_mut(&id.0) {
                                let d: Vec2 = pos - f.last_pos;
                                f.last_pos = pos;
                                if pos.distance(f.start_pos) > TAP_MAX_DISTANCE {
                                    f.moved = true;
                                }
                                d
                            } else {
                                Vec2::ZERO
                            };

                            if self.fingers.len() == 1 {
                                if delta != Vec2::ZERO {
                                    let scaled = delta * sensitivity;
                                    self.cursor = clamp_to_rect(self.cursor + scaled, screen);
                                    cursor_moved = true;
                                }
                            } else if self.fingers.len() >= 2 && delta != Vec2::ZERO {
                                self.two_finger_moved = true;
                                let dir = if natural_scroll { 1.0 } else { -1.0 };
                                let scroll_delta = delta * (0.65 * scroll_speed * dir);
                                emitted_events.push(Event::MouseWheel {
                                    unit: egui::MouseWheelUnit::Point,
                                    delta: scroll_delta,
                                    modifiers: Modifiers::NONE,
                                    phase: TouchPhase::Move,
                                });
                            }
                        }
                        TouchPhase::End | TouchPhase::Cancel => {
                            let removed = self.fingers.remove(&id.0);

                            if self.drag_locked_left && self.fingers.is_empty() {
                                self.drag_locked_left = false;
                                if self.left_down {
                                    self.left_down = false;
                                    emitted_events.push(Event::PointerButton {
                                        pos: self.cursor,
                                        button: PointerButton::Primary,
                                        pressed: false,
                                        modifiers: Modifiers::NONE,
                                    });
                                }
                            } else if let Some(finger) = removed {
                                let quick = now.duration_since(finger.start_time) <= TAP_MAX_DURATION;
                                if phase == TouchPhase::End && quick && !finger.moved {
                                    if let Some(two_start) = self.two_finger_start {
                                        if two_finger_rmb
                                            && !self.two_finger_moved
                                            && now.duration_since(two_start) <= TAP_MAX_DURATION
                                            && self.fingers.is_empty()
                                        {
                                            emitted_events.push(Event::PointerButton {
                                                pos: self.cursor,
                                                button: PointerButton::Secondary,
                                                pressed: true,
                                                modifiers: Modifiers::NONE,
                                            });
                                            emitted_events.push(Event::PointerButton {
                                                pos: self.cursor,
                                                button: PointerButton::Secondary,
                                                pressed: false,
                                                modifiers: Modifiers::NONE,
                                            });
                                            self.two_finger_start = None;
                                        }
                                    } else if tap_click && self.fingers.is_empty() {
                                        self.last_tap_at = Some(now);
                                        self.last_tap_pos = Some(pos);
                                        emitted_events.push(Event::PointerButton {
                                            pos: self.cursor,
                                            button: PointerButton::Primary,
                                            pressed: true,
                                            modifiers: Modifiers::NONE,
                                        });
                                        emitted_events.push(Event::PointerButton {
                                            pos: self.cursor,
                                            button: PointerButton::Primary,
                                            pressed: false,
                                            modifiers: Modifiers::NONE,
                                        });
                                    }
                                }
                            }

                            if self.fingers.is_empty() {
                                self.two_finger_start = None;
                                self.two_finger_moved = false;
                            }
                        }
                    }
                }
                other => kept_events.push(other),
            }
        }

        if cursor_moved {
            emitted_events.insert(0, Event::PointerMoved(self.cursor));
        }

        kept_events.extend(emitted_events);
        raw.events = kept_events;
    }

    /// Renders the floating/fullscreen trackpad UI, edge restore pill, and virtual cursor,
    /// and updates `zones.virtual_mouse_pad` / `zones.virtual_mouse_pill`.
    pub fn show(
        &mut self,
        ctx: &Context,
        safe_rect: Rect,
        kb_open: bool,
        zones: &mut Zones,
    ) {
        zones.virtual_mouse_pad = None;
        zones.virtual_mouse_pill = None;
        self.active_rect = None;
        self.surface_rect = None;
        self.pill_rect = None;

        if rs::take_virtual_mouse_reset() {
            self.pos = None;
            self.size = None;
            self.mode = PadMode::Floating;
        }

        if !rs::virtual_mouse_enabled() {
            return;
        }
        if kb_open && rs::virtual_mouse_auto_hide() {
            return;
        }
        let bounds = if safe_rect.is_positive() {
            safe_rect
        } else {
            ctx.content_rect()
        };
        if !bounds.is_positive() {
            return;
        }

        if !self.cursor_initialized {
            self.cursor = bounds.center();
            self.cursor_initialized = true;
        } else {
            self.cursor = clamp_to_rect(self.cursor, bounds);
        }

        let opacity = (rs::virtual_mouse_opacity_pct() as f32 / 100.0).clamp(0.25, 1.0);

        match self.mode {
            PadMode::Collapsed => {
                self.show_restore_pill(ctx, bounds, opacity, zones);
            }
            PadMode::FullScreen => {
                self.show_fullscreen_overlay(ctx, bounds, opacity, zones);
            }
            PadMode::Floating => {
                self.show_floating_pad(ctx, bounds, opacity, zones);
            }
        }

        self.paint_cursor(ctx);
    }

    fn trackpad_hit_rect(&self, screen: Rect) -> Option<Rect> {
        match self.mode {
            PadMode::Collapsed => None,
            PadMode::FullScreen => Some(screen),
            PadMode::Floating => self.surface_rect,
        }
    }

    fn show_restore_pill(&mut self, ctx: &Context, bounds: Rect, opacity: f32, zones: &mut Zones) {
        let pill_pos = Pos2::new(
            bounds.right() - PILL_SIZE.x - 10.0,
            bounds.center().y - PILL_SIZE.y * 0.5,
        );
        let rect = Rect::from_min_size(pill_pos, PILL_SIZE);
        self.pill_rect = Some(rect);
        self.active_rect = Some(rect);
        zones.virtual_mouse_pill = Some(rect);

        egui::Area::new(Id::new("rostudio_virtual_mouse_pill"))
            .order(Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(PILL_SIZE, Sense::click());
                let bg = Color32::from_rgba_unmultiplied(24, 28, 36, (220.0 * opacity) as u8);
                let stroke = Stroke::new(1.2, Color32::from_rgb(96, 165, 250));
                ui.painter()
                    .rect(r, CornerRadius::same(12), bg, stroke, StrokeKind::Inside);
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "VM",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
                if resp.clicked() {
                    self.mode = PadMode::Floating;
                }
            });
    }

    fn show_fullscreen_overlay(
        &mut self,
        ctx: &Context,
        bounds: Rect,
        opacity: f32,
        zones: &mut Zones,
    ) {
        self.surface_rect = Some(bounds);
        self.active_rect = Some(bounds);
        zones.virtual_mouse_pad = Some(bounds);

        let bar_size = Vec2::new(260.0, 34.0);
        let bar_pos = Pos2::new(
            bounds.center().x - bar_size.x * 0.5,
            bounds.bottom() - bar_size.y - 12.0,
        );
        egui::Area::new(Id::new("rostudio_virtual_mouse_fullscreen_bar"))
            .order(Order::Foreground)
            .fixed_pos(bar_pos)
            .show(ctx, |ui| {
                let bg = Color32::from_rgba_unmultiplied(18, 22, 30, (225.0 * opacity) as u8);
                egui::Frame::NONE
                    .fill(bg)
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(1.0, Color32::from_gray(75)))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            self.draw_mouse_button(ui, "LMB", PointerButton::Primary, self.left_down);
                            self.draw_mouse_button(ui, "MMB", PointerButton::Middle, self.middle_down);
                            self.draw_mouse_button(ui, "RMB", PointerButton::Secondary, self.right_down);
                            if ui.small_button("Pad").clicked() {
                                self.mode = PadMode::Floating;
                            }
                            if ui.small_button("Hide").clicked() {
                                self.mode = PadMode::Collapsed;
                            }
                        });
                    });
            });
    }

    fn show_floating_pad(&mut self, ctx: &Context, bounds: Rect, opacity: f32, zones: &mut Zones) {
        let mut pad_size = self
            .size
            .unwrap_or(DEFAULT_PAD_SIZE)
            .clamp(MIN_PAD_SIZE, MAX_PAD_SIZE);
        pad_size.x = pad_size.x.min((bounds.width() - 16.0).max(MIN_PAD_SIZE.x));
        pad_size.y = pad_size.y.min((bounds.height() - 16.0).max(MIN_PAD_SIZE.y));

        let default_pos = Pos2::new(
            bounds.right() - pad_size.x - 16.0,
            bounds.bottom() - pad_size.y - 16.0,
        );
        let mut pad_pos = self.pos.unwrap_or(default_pos);
        pad_pos.x = pad_pos
            .x
            .clamp(bounds.left() + 4.0, (bounds.right() - pad_size.x - 4.0).max(bounds.left() + 4.0));
        pad_pos.y = pad_pos
            .y
            .clamp(bounds.top() + 4.0, (bounds.bottom() - pad_size.y - 4.0).max(bounds.top() + 4.0));

        let pad_rect = Rect::from_min_size(pad_pos, pad_size);
        let surface_rect = Rect::from_min_max(
            Pos2::new(pad_rect.left() + 4.0, pad_rect.top() + HEADER_HEIGHT),
            Pos2::new(pad_rect.right() - 4.0, pad_rect.bottom() - BUTTON_BAR_HEIGHT),
        );

        self.active_rect = Some(pad_rect);
        self.surface_rect = Some(surface_rect);
        zones.virtual_mouse_pad = Some(pad_rect);

        egui::Area::new(Id::new("rostudio_virtual_mouse_pad"))
            .order(Order::Foreground)
            .fixed_pos(pad_pos)
            .show(ctx, |ui| {
                let bg = Color32::from_rgba_unmultiplied(18, 22, 30, (220.0 * opacity) as u8);
                let surface_bg = Color32::from_rgba_unmultiplied(28, 34, 46, (210.0 * opacity) as u8);
                let border = Stroke::new(1.0, Color32::from_rgba_unmultiplied(110, 130, 165, 190));

                let (full_rect, _) = ui.allocate_exact_size(pad_size, Sense::hover());
                ui.painter()
                    .rect(full_rect, CornerRadius::same(10), bg, border, StrokeKind::Inside);

                // Header bar (drag to move + mode controls).
                let header_rect =
                    Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), HEADER_HEIGHT));
                let header_resp = ui.interact(
                    header_rect,
                    Id::new("rostudio_vm_drag_header"),
                    Sense::drag(),
                );
                if header_resp.dragged() {
                    pad_pos += header_resp.drag_delta();
                    self.pos = Some(pad_pos);
                }

                ui.painter().text(
                    Pos2::new(header_rect.left() + 10.0, header_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Trackpad",
                    FontId::proportional(11.5),
                    Color32::from_gray(215),
                );

                let controls_rect = Rect::from_min_max(
                    Pos2::new(header_rect.right() - 92.0, header_rect.top() + 2.0),
                    Pos2::new(header_rect.right() - 4.0, header_rect.bottom() - 2.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(controls_rect), |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("Full").clicked() {
                            self.mode = PadMode::FullScreen;
                        }
                        if ui.small_button("_").clicked() {
                            self.mode = PadMode::Collapsed;
                        }
                    });
                });

                // Touchpad surface.
                let pad_surface = Rect::from_min_max(
                    Pos2::new(full_rect.left() + 4.0, full_rect.top() + HEADER_HEIGHT),
                    Pos2::new(full_rect.right() - 4.0, full_rect.bottom() - BUTTON_BAR_HEIGHT),
                );
                ui.painter().rect(
                    pad_surface,
                    CornerRadius::same(6),
                    surface_bg,
                    Stroke::new(0.8, Color32::from_gray(60)),
                    StrokeKind::Inside,
                );

                // Bottom L / M / R mouse buttons + bottom-right resize grip.
                let bar_rect = Rect::from_min_max(
                    Pos2::new(full_rect.left() + 4.0, full_rect.bottom() - BUTTON_BAR_HEIGHT + 2.0),
                    Pos2::new(full_rect.right() - 22.0, full_rect.bottom() - 3.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                    ui.columns(3, |cols| {
                        self.draw_mouse_button(&mut cols[0], "L", PointerButton::Primary, self.left_down);
                        self.draw_mouse_button(&mut cols[1], "M", PointerButton::Middle, self.middle_down);
                        self.draw_mouse_button(&mut cols[2], "R", PointerButton::Secondary, self.right_down);
                    });
                });

                let grip_rect = Rect::from_min_max(
                    Pos2::new(full_rect.right() - 20.0, full_rect.bottom() - 20.0),
                    full_rect.max,
                );
                let grip_resp = ui.interact(
                    grip_rect,
                    Id::new("rostudio_vm_resize_grip"),
                    Sense::drag(),
                );
                if grip_resp.dragged() {
                    let next_size = (pad_size + grip_resp.drag_delta()).clamp(MIN_PAD_SIZE, MAX_PAD_SIZE);
                    self.size = Some(next_size);
                }
                ui.painter().line_segment(
                    [
                        Pos2::new(grip_rect.left() + 5.0, grip_rect.bottom() - 4.0),
                        Pos2::new(grip_rect.right() - 4.0, grip_rect.top() + 5.0),
                    ],
                    Stroke::new(1.5, Color32::from_gray(145)),
                );
            });
    }

    fn draw_mouse_button(&mut self, ui: &mut egui::Ui, label: &str, button: PointerButton, active: bool) {
        let fill = if active {
            Color32::from_rgb(59, 130, 246)
        } else {
            Color32::from_rgb(38, 45, 58)
        };
        let btn = egui::Button::new(label)
            .fill(fill)
            .corner_radius(CornerRadius::same(5));
        let resp = ui.add_sized(Vec2::new(ui.available_width().max(28.0), 22.0), btn);
        if resp.is_pointer_button_down_on() && !active {
            self.pending_clicks.push((button, true));
        } else if resp.clicked() && active {
            self.pending_clicks.push((button, false));
        } else if !resp.is_pointer_button_down_on() && active && !self.drag_locked_left {
            self.pending_clicks.push((button, false));
        }
    }

    fn paint_cursor(&self, ctx: &Context) {
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rostudio_vm_cursor")));
        let p = self.cursor;
        let tip = [
            p,
            p + Vec2::new(0.0, 15.0),
            p + Vec2::new(4.2, 11.4),
            p + Vec2::new(7.4, 17.0),
            p + Vec2::new(9.8, 15.6),
            p + Vec2::new(6.6, 10.0),
            p + Vec2::new(11.5, 9.6),
        ];
        painter.add(egui::Shape::convex_polygon(
            tip.to_vec(),
            Color32::WHITE,
            Stroke::new(1.2, Color32::BLACK),
        ));
    }
}

fn clamp_to_rect(p: Pos2, r: Rect) -> Pos2 {
    Pos2::new(
        p.x.clamp(r.left(), r.right()),
        p.y.clamp(r.top(), r.bottom()),
    )
}
