//! Clean-room JNI-to-Rust soft-keyboard (IME), hardware keyboard, and Android
//! mouse/pointer-capture event bridge.
//!
//! All callbacks from `RoStudioActivity.java` enqueue operations into a
//! lock-guarded FIFO queue (or atomic state slots) without touching `egui`
//! directly. `before_frame` drains the queue on the render thread before each
//! frame and paints the virtual cursor when a hardware mouse is active.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

use egui::{
    Color32, Context, Event, Id, Key, LayerId, Modifiers, Order, PointerButton, Pos2, RawInput,
    Stroke, Vec2,
};

// Android MotionEvent action constants.
const ACTION_DOWN: i32 = 0;
const ACTION_UP: i32 = 1;
const ACTION_MOVE: i32 = 2;
const ACTION_HOVER_MOVE: i32 = 7;
const ACTION_SCROLL: i32 = 8;
const ACTION_BUTTON_PRESS: i32 = 11;
const ACTION_BUTTON_RELEASE: i32 = 12;

// Android MotionEvent button bitmask flags.
const BUTTON_PRIMARY: i32 = 1 << 0;
const BUTTON_SECONDARY: i32 = 1 << 1;
const BUTTON_TERTIARY: i32 = 1 << 2;
const BUTTON_BACK: i32 = 1 << 3;
const BUTTON_FORWARD: i32 = 1 << 4;

// Android KeyEvent meta flags.
const META_SHIFT_ON: i32 = 0x1;
const META_ALT_ON: i32 = 0x2;
const META_CTRL_ON: i32 = 0x1000;
const META_META_ON: i32 = 0x10000;

#[derive(Debug)]
enum BridgeOp {
    CommitText(String),
    Delete {
        before: i32,
        after: i32,
    },
    ImeKey {
        key_code: i32,
        down: bool,
    },
    ImeAction(i32),
    CursorMove(i32),
    HardwareKey {
        key_code: i32,
        meta_state: i32,
        down: bool,
        repeat: bool,
    },
    Mouse {
        action: i32,
        dx: f32,
        dy: f32,
        button_state: i32,
        action_button: i32,
        scroll_x: f32,
        scroll_y: f32,
        abs_x: f32,
        abs_y: f32,
        is_captured: bool,
    },
}

struct MouseState {
    cursor_px: Pos2,
    initialized: bool,
    prev_button_mask: i32,
}

impl Default for MouseState {
    fn default() -> Self {
        Self {
            cursor_px: Pos2::ZERO,
            initialized: false,
            prev_button_mask: 0,
        }
    }
}

static QUEUE: OnceLock<Mutex<VecDeque<BridgeOp>>> = OnceLock::new();
static MOUSE_STATE: OnceLock<Mutex<MouseState>> = OnceLock::new();

static HARDWARE_MOUSE_ACTIVE: AtomicBool = AtomicBool::new(false);
static POINTER_CAPTURED: AtomicBool = AtomicBool::new(false);
static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);

static IME_VIS_RECEIVED: AtomicBool = AtomicBool::new(false);
static IME_VISIBLE: AtomicBool = AtomicBool::new(false);
static IME_BOTTOM_PX: AtomicI32 = AtomicI32::new(0);

static CUTOUT_RECEIVED: AtomicBool = AtomicBool::new(false);
static CUTOUT_INSETS: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];

fn queue() -> &'static Mutex<VecDeque<BridgeOp>> {
    QUEUE.get_or_init(|| Mutex::new(VecDeque::with_capacity(64)))
}

fn mouse_state() -> &'static Mutex<MouseState> {
    MOUSE_STATE.get_or_init(|| Mutex::new(MouseState::default()))
}

fn push_op(op: BridgeOp) {
    let mut q = queue().lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= 1024 {
        q.pop_front();
    }
    q.push_back(op);
    super::lifecycle::wake();
}

/// Decodes a Java `String` committed by the soft keyboard via JNI and queues it.
///
/// # Safety
/// Must be invoked by the JVM with valid `JNIEnv*` and `jstring` handles.
pub unsafe fn jni_commit_text(env: *mut c_void, text: *mut c_void) {
    if env.is_null() || text.is_null() {
        return;
    }
    let env_ptr = env as *mut jni::sys::JNIEnv;
    let jstr = text as jni::sys::jstring;
    let decoded = unsafe {
        let Some(vtable) = (*env_ptr).as_ref() else {
            return;
        };
        let len = (vtable.v1_1.GetStringLength)(env_ptr, jstr);
        if len <= 0 {
            return;
        }
        let ptr = (vtable.v1_1.GetStringChars)(env_ptr, jstr, std::ptr::null_mut());
        if ptr.is_null() {
            return;
        }
        let slice = std::slice::from_raw_parts(ptr, len as usize);
        let s = String::from_utf16_lossy(slice);
        (vtable.v1_1.ReleaseStringChars)(env_ptr, jstr, ptr);
        s
    };
    if !decoded.is_empty() {
        push_op(BridgeOp::CommitText(decoded));
    }
}

pub fn on_delete(before: i32, after: i32) {
    if before > 0 || after > 0 {
        push_op(BridgeOp::Delete { before, after });
    }
}

pub fn on_key(key_code: i32, down: bool) {
    push_op(BridgeOp::ImeKey { key_code, down });
}

pub fn on_action(action: i32) {
    push_op(BridgeOp::ImeAction(action));
}

pub fn on_cursor_move(delta: i32) {
    if delta != 0 {
        push_op(BridgeOp::CursorMove(delta));
    }
}

pub fn on_hardware_key(key_code: i32, meta_state: i32, down: bool, repeat: bool) {
    push_op(BridgeOp::HardwareKey {
        key_code,
        meta_state,
        down,
        repeat,
    });
}

#[allow(clippy::too_many_arguments)]
pub fn on_mouse_capture(
    action: i32,
    dx: f32,
    dy: f32,
    button_state: i32,
    action_button: i32,
    scroll_x: f32,
    scroll_y: f32,
    abs_x: f32,
    abs_y: f32,
    is_captured: bool,
) {
    push_op(BridgeOp::Mouse {
        action,
        dx,
        dy,
        button_state,
        action_button,
        scroll_x,
        scroll_y,
        abs_x,
        abs_y,
        is_captured,
    });
}

pub fn on_hardware_mouse_detected(active: bool) {
    HARDWARE_MOUSE_ACTIVE.store(active, Ordering::Release);
    super::lifecycle::wake();
}

pub fn on_pointer_capture_changed(has_capture: bool) {
    POINTER_CAPTURED.store(has_capture, Ordering::Release);
    super::lifecycle::wake();
}

pub fn on_ime_visibility(visible: bool, bottom_inset_px: i32) {
    IME_VISIBLE.store(visible, Ordering::Release);
    IME_BOTTOM_PX.store(bottom_inset_px.max(0), Ordering::Release);
    IME_VIS_RECEIVED.store(true, Ordering::Release);
    super::lifecycle::wake();
}

pub fn on_display_cutout_insets(left: i32, top: i32, right: i32, bottom: i32) {
    CUTOUT_INSETS[0].store(left.max(0), Ordering::Release);
    CUTOUT_INSETS[1].store(top.max(0), Ordering::Release);
    CUTOUT_INSETS[2].store(right.max(0), Ordering::Release);
    CUTOUT_INSETS[3].store(bottom.max(0), Ordering::Release);
    CUTOUT_RECEIVED.store(true, Ordering::Release);
    super::lifecycle::wake();
}

pub fn display_cutout_insets_px() -> Option<[i32; 4]> {
    if !CUTOUT_RECEIVED.load(Ordering::Acquire) {
        return None;
    }
    Some([
        CUTOUT_INSETS[0].load(Ordering::Relaxed),
        CUTOUT_INSETS[1].load(Ordering::Relaxed),
        CUTOUT_INSETS[2].load(Ordering::Relaxed),
        CUTOUT_INSETS[3].load(Ordering::Relaxed),
    ])
}

pub fn ime_visibility() -> Option<(bool, i32)> {
    if !IME_VIS_RECEIVED.load(Ordering::Acquire) {
        return None;
    }
    Some((
        IME_VISIBLE.load(Ordering::Acquire),
        IME_BOTTOM_PX.load(Ordering::Acquire),
    ))
}

pub fn set_cursor_hidden(hidden: bool) {
    CURSOR_HIDDEN.store(hidden, Ordering::Release);
}

pub fn set_ime_open(open: bool) -> bool {
    use jni::objects::JValue;
    use jni::{jni_sig, jni_str};

    super::jni::with_activity(|env, activity| {
        env.call_method(
            activity,
            jni_str!("setImeOpen"),
            jni_sig!("(Z)V"),
            &[JValue::Bool(open)],
        )?;
        Ok(())
    })
    .is_ok()
}

pub fn reset_composing() {
    use jni::{jni_sig, jni_str};

    let _ = super::jni::with_activity(|env, activity| {
        env.call_method(activity, jni_str!("resetImeComposing"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

pub fn sync_surrounding_text(window: &str, sel_start_utf16: usize, sel_end_utf16: usize) {
    let start = sel_start_utf16.min(i32::MAX as usize) as i32;
    let end = sel_end_utf16.min(i32::MAX as usize) as i32;
    let _ = super::jni::update_surrounding_text(window, start, end);
}

/// Drains queued JNI events into `raw.events` before `egui` processes the frame
/// and draws the virtual mouse cursor when an uncaptured hardware mouse is active.
pub fn before_frame(ctx: &Context, raw: &mut RawInput) {
    let ops: Vec<BridgeOp> = {
        let mut q = queue().lock().unwrap_or_else(|e| e.into_inner());
        q.drain(..).collect()
    };

    let ppp = ctx.pixels_per_point().max(0.01);
    let screen_rect = ctx.content_rect();

    for op in ops {
        match op {
            BridgeOp::CommitText(text) => {
                raw.events.push(Event::Text(text));
            }
            BridgeOp::Delete { before, after } => {
                for _ in 0..before.clamp(0, 64) {
                    emit_key_tap(&mut raw.events, Key::Backspace, Modifiers::NONE);
                }
                for _ in 0..after.clamp(0, 64) {
                    emit_key_tap(&mut raw.events, Key::Delete, Modifiers::NONE);
                }
            }
            BridgeOp::ImeKey { key_code, down } => {
                if let Some(key) = map_android_keycode(key_code) {
                    raw.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: down,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            BridgeOp::ImeAction(_action) => {
                emit_key_tap(&mut raw.events, Key::Enter, Modifiers::NONE);
            }
            BridgeOp::CursorMove(delta) => {
                let key = if delta < 0 {
                    Key::ArrowLeft
                } else {
                    Key::ArrowRight
                };
                for _ in 0..delta.unsigned_abs().min(64) {
                    emit_key_tap(&mut raw.events, key, Modifiers::NONE);
                }
            }
            BridgeOp::HardwareKey {
                key_code,
                meta_state,
                down,
                repeat,
            } => {
                if let Some(key) = map_android_keycode(key_code) {
                    let modifiers = decode_modifiers(meta_state);
                    raw.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: down,
                        repeat,
                        modifiers,
                    });
                }
            }
            BridgeOp::Mouse {
                action,
                dx,
                dy,
                button_state,
                action_button,
                scroll_x,
                scroll_y,
                abs_x,
                abs_y,
                is_captured,
            } => {
                let mut ms = mouse_state().lock().unwrap_or_else(|e| e.into_inner());
                if !ms.initialized && screen_rect.is_positive() {
                    ms.cursor_px = Pos2::new(
                        screen_rect.center().x * ppp,
                        screen_rect.center().y * ppp,
                    );
                    ms.initialized = true;
                }

                if is_captured {
                    if dx != 0.0 || dy != 0.0 {
                        raw.events
                            .push(Event::MouseMoved(Vec2::new(dx / ppp, dy / ppp)));
                    }
                } else {
                    if abs_x.is_finite() && abs_y.is_finite() {
                        ms.cursor_px = Pos2::new(abs_x, abs_y);
                    } else if dx != 0.0 || dy != 0.0 {
                        ms.cursor_px.x += dx;
                        ms.cursor_px.y += dy;
                    }
                    let logical = Pos2::new(ms.cursor_px.x / ppp, ms.cursor_px.y / ppp);
                    if action == ACTION_MOVE || action == ACTION_HOVER_MOVE {
                        raw.events.push(Event::PointerMoved(logical));
                    }
                }

                let logical = Pos2::new(ms.cursor_px.x / ppp, ms.cursor_px.y / ppp);

                if action == ACTION_SCROLL && (scroll_x != 0.0 || scroll_y != 0.0) {
                    raw.events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: Vec2::new(scroll_x, scroll_y),
                        modifiers: Modifiers::NONE,
                        phase: egui::TouchPhase::Move,
                    });
                }

                let changed_mask = button_state ^ ms.prev_button_mask;
                if changed_mask != 0 {
                    for (flag, button) in decode_mouse_buttons(changed_mask) {
                        let pressed = (button_state & flag) != 0;
                        raw.events.push(Event::PointerButton {
                            pos: logical,
                            button,
                            pressed,
                            modifiers: Modifiers::NONE,
                        });
                    }
                } else if (action == ACTION_BUTTON_PRESS || action == ACTION_DOWN)
                    && action_button != 0
                {
                    for (_, button) in decode_mouse_buttons(action_button) {
                        raw.events.push(Event::PointerButton {
                            pos: logical,
                            button,
                            pressed: true,
                            modifiers: Modifiers::NONE,
                        });
                    }
                } else if (action == ACTION_BUTTON_RELEASE || action == ACTION_UP)
                    && action_button != 0
                {
                    for (_, button) in decode_mouse_buttons(action_button) {
                        raw.events.push(Event::PointerButton {
                            pos: logical,
                            button,
                            pressed: false,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
                ms.prev_button_mask = button_state;
            }
        }
    }

    if HARDWARE_MOUSE_ACTIVE.load(Ordering::Acquire)
        && !POINTER_CAPTURED.load(Ordering::Acquire)
        && !CURSOR_HIDDEN.load(Ordering::Acquire)
    {
        let ms = mouse_state().lock().unwrap_or_else(|e| e.into_inner());
        if ms.initialized {
            let p = Pos2::new(ms.cursor_px.x / ppp, ms.cursor_px.y / ppp);
            paint_hardware_cursor(ctx, p);
        }
    }
}

fn emit_key_tap(events: &mut Vec<Event>, key: Key, modifiers: Modifiers) {
    events.push(Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    });
    events.push(Event::Key {
        key,
        physical_key: Some(key),
        pressed: false,
        repeat: false,
        modifiers,
    });
}

/// Decodes Android `MotionEvent` button bitmask flags into `(bitflag, PointerButton)` pairs.
pub fn decode_mouse_buttons(mask: i32) -> Vec<(i32, PointerButton)> {
    let mut out = Vec::new();
    if (mask & BUTTON_PRIMARY) != 0 {
        out.push((BUTTON_PRIMARY, PointerButton::Primary));
    }
    if (mask & BUTTON_SECONDARY) != 0 {
        out.push((BUTTON_SECONDARY, PointerButton::Secondary));
    }
    if (mask & BUTTON_TERTIARY) != 0 {
        out.push((BUTTON_TERTIARY, PointerButton::Middle));
    }
    if (mask & BUTTON_BACK) != 0 {
        out.push((BUTTON_BACK, PointerButton::Extra1));
    }
    if (mask & BUTTON_FORWARD) != 0 {
        out.push((BUTTON_FORWARD, PointerButton::Extra2));
    }
    out
}

fn decode_modifiers(meta_state: i32) -> Modifiers {
    let ctrl = (meta_state & META_CTRL_ON) != 0;
    let mac_cmd = (meta_state & META_META_ON) != 0;
    Modifiers {
        alt: (meta_state & META_ALT_ON) != 0,
        ctrl,
        shift: (meta_state & META_SHIFT_ON) != 0,
        mac_cmd,
        command: ctrl || mac_cmd,
    }
}

fn map_android_keycode(code: i32) -> Option<Key> {
    match code {
        7 => Some(Key::Num0),
        8 => Some(Key::Num1),
        9 => Some(Key::Num2),
        10 => Some(Key::Num3),
        11 => Some(Key::Num4),
        12 => Some(Key::Num5),
        13 => Some(Key::Num6),
        14 => Some(Key::Num7),
        15 => Some(Key::Num8),
        16 => Some(Key::Num9),
        19 => Some(Key::ArrowUp),
        20 => Some(Key::ArrowDown),
        21 => Some(Key::ArrowLeft),
        22 => Some(Key::ArrowRight),
        29 => Some(Key::A),
        30 => Some(Key::B),
        31 => Some(Key::C),
        32 => Some(Key::D),
        33 => Some(Key::E),
        34 => Some(Key::F),
        35 => Some(Key::G),
        36 => Some(Key::H),
        37 => Some(Key::I),
        38 => Some(Key::J),
        39 => Some(Key::K),
        40 => Some(Key::L),
        41 => Some(Key::M),
        42 => Some(Key::N),
        43 => Some(Key::O),
        44 => Some(Key::P),
        45 => Some(Key::Q),
        46 => Some(Key::R),
        47 => Some(Key::S),
        48 => Some(Key::T),
        49 => Some(Key::U),
        50 => Some(Key::V),
        51 => Some(Key::W),
        52 => Some(Key::X),
        53 => Some(Key::Y),
        54 => Some(Key::Z),
        61 => Some(Key::Tab),
        62 => Some(Key::Space),
        66 | 160 => Some(Key::Enter),
        67 => Some(Key::Backspace),
        111 => Some(Key::Escape),
        112 => Some(Key::Delete),
        122 => Some(Key::Home),
        123 => Some(Key::End),
        92 => Some(Key::PageUp),
        93 => Some(Key::PageDown),
        131 => Some(Key::F1),
        132 => Some(Key::F2),
        133 => Some(Key::F3),
        134 => Some(Key::F4),
        135 => Some(Key::F5),
        136 => Some(Key::F6),
        137 => Some(Key::F7),
        138 => Some(Key::F8),
        139 => Some(Key::F9),
        140 => Some(Key::F10),
        141 => Some(Key::F11),
        142 => Some(Key::F12),
        _ => None,
    }
}

fn paint_hardware_cursor(ctx: &Context, p: Pos2) {
    let painter = ctx.layer_painter(LayerId::new(
        Order::Tooltip,
        Id::new("rostudio_android_hw_cursor"),
    ));
    let arrow = vec![
        p,
        p + Vec2::new(0.0, 14.0),
        p + Vec2::new(3.8, 10.8),
        p + Vec2::new(6.8, 16.0),
        p + Vec2::new(9.0, 14.8),
        p + Vec2::new(6.0, 9.4),
        p + Vec2::new(10.8, 9.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        arrow,
        Color32::WHITE,
        Stroke::new(1.1, Color32::BLACK),
    ));
}
