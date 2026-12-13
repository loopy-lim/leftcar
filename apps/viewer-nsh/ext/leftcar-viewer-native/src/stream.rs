use base64::Engine as _;
use nsh_core::prelude::JsObject;
use std::net::UdpSocket;
use std::path::Path;
use viewer_app_core::pairing::CancelToken;
use viewer_app_core::session::ControlSession;

/// Active stream session parameters returned after negotiating `startStream`.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StreamLaunchView {
    /// Host-assigned session identifier.
    pub session_id: u32,
    /// Native renderer instance key (`src-<port>`).
    pub instance_id: String,
    /// Local UDP media port bound for this stream.
    pub port: u16,
    /// Remote host IP or hostname.
    pub host: String,
    /// Negotiated stream width in pixels.
    pub width: u32,
    /// Negotiated stream height in pixels.
    pub height: u32,
    /// Negotiated target frame rate.
    pub fps: u32,
}

/// Live native decoder and remote-input status counters.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StreamStatsView {
    /// Whether the native stream renderer is currently alive.
    pub alive: bool,
    /// Total video frames rendered onto the native surface.
    pub rendered_frames: u32,
    /// Frames skipped because a newer frame was already ready.
    pub stale_skips: u32,
    /// Decoder input drops.
    pub input_drops: u32,
    /// Frame sequence gaps observed by receiver.
    pub gaps: u32,
    /// Latest decoder feed latency in milliseconds.
    pub feed_ms: u32,
    /// Remote input status (`-1` waiting, `0` locked by host, `1` active).
    pub input_status: i32,
}

fn pick_available_udp_port() -> Result<u16, String> {
    for port in 5001..=5016 {
        if UdpSocket::bind(("0.0.0.0", port)).is_ok() {
            return Ok(port);
        }
    }
    let sock = UdpSocket::bind(("0.0.0.0", 0))
        .map_err(|e| format!("Failed to allocate local UDP port: {e}"))?;
    sock.local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("Failed to read local UDP port: {e}"))
}

fn generate_media_key() -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    getrandom::getrandom(&mut key).map_err(|e| format!("CSPRNG failed: {e}"))?;
    Ok(key)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const MAX_TEXT_CHUNK_BYTES: usize = 200;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const MAX_DISTINCT_NON_ASCII_CHARS: usize = 6;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const ANDROID_KEYCODE_ENTER: u32 = 66;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const ANDROID_META_SHIFT: u32 = 1;

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn is_remote_android_key(key_code: i32) -> bool {
    !matches!(
        key_code,
        3   // KEYCODE_HOME
        | 4 // KEYCODE_BACK
        | 24 // KEYCODE_VOLUME_UP
        | 25 // KEYCODE_VOLUME_DOWN
        | 26 // KEYCODE_POWER
        | 164 // KEYCODE_VOLUME_MUTE
        | 187 // KEYCODE_APP_SWITCH
    )
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn us_baseline_char(key_code: i32) -> Option<u32> {
    match key_code {
        29..=54 => Some('A' as u32 + (key_code - 29) as u32),
        7..=16 => Some('0' as u32 + (key_code - 7) as u32),
        55 => Some(',' as u32),
        56 => Some('.' as u32),
        69 => Some('-' as u32),
        70 => Some('=' as u32),
        71 => Some('[' as u32),
        72 => Some(']' as u32),
        73 => Some('\\' as u32),
        74 => Some(';' as u32),
        75 => Some('\'' as u32),
        76 => Some('/' as u32),
        68 => Some('`' as u32),
        62 => Some(' ' as u32),
        _ => None,
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn non_us_printable_char(key_code: i32, meta_state: i32, unicode_char: i32) -> Option<char> {
    const META_SHIFT_ON: i32 = 0x1;
    const META_SHIFT_LEFT_ON: i32 = 0x40;
    const META_SHIFT_RIGHT_ON: i32 = 0x80;
    const META_CAPS_LOCK_ON: i32 = 0x100000;
    let shift_mask = META_SHIFT_ON | META_SHIFT_LEFT_ON | META_SHIFT_RIGHT_ON;
    let allowed = shift_mask | META_CAPS_LOCK_ON;
    if (meta_state & !allowed) != 0 || (meta_state & shift_mask) != 0 {
        return None;
    }
    if unicode_char < 0x20 || unicode_char == 0x7f || (0x80..=0x9f).contains(&unicode_char) {
        return None;
    }
    let baseline = us_baseline_char(key_code)?;
    let ch = char::from_u32(unicode_char as u32)?;
    let label = if ch.is_ascii_lowercase() {
        (ch as u32) - ('a' as u32 - 'A' as u32)
    } else {
        unicode_char as u32
    };
    (label != baseline).then_some(ch)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn ascii_char_to_android_key(ch: char) -> Option<(u32, u32)> {
    match ch {
        'a'..='z' => Some((29 + (ch as u32 - 'a' as u32), 0)),
        'A'..='Z' => Some((29 + (ch as u32 - 'A' as u32), ANDROID_META_SHIFT)),
        '0'..='9' => Some((7 + (ch as u32 - '0' as u32), 0)),
        ' ' => Some((62, 0)),
        '\t' => Some((61, 0)),
        ',' => Some((55, 0)),
        '<' => Some((55, ANDROID_META_SHIFT)),
        '.' => Some((56, 0)),
        '>' => Some((56, ANDROID_META_SHIFT)),
        '-' => Some((69, 0)),
        '_' => Some((69, ANDROID_META_SHIFT)),
        '=' => Some((70, 0)),
        '+' => Some((70, ANDROID_META_SHIFT)),
        '[' => Some((71, 0)),
        '{' => Some((71, ANDROID_META_SHIFT)),
        ']' => Some((72, 0)),
        '}' => Some((72, ANDROID_META_SHIFT)),
        '\\' => Some((73, 0)),
        '|' => Some((73, ANDROID_META_SHIFT)),
        ';' => Some((74, 0)),
        ':' => Some((74, ANDROID_META_SHIFT)),
        '\'' => Some((75, 0)),
        '"' => Some((75, ANDROID_META_SHIFT)),
        '/' => Some((76, 0)),
        '?' => Some((76, ANDROID_META_SHIFT)),
        '`' => Some((68, 0)),
        '~' => Some((68, ANDROID_META_SHIFT)),
        '!' => Some((8, ANDROID_META_SHIFT)),
        '@' => Some((9, ANDROID_META_SHIFT)),
        '#' => Some((10, ANDROID_META_SHIFT)),
        '$' => Some((11, ANDROID_META_SHIFT)),
        '%' => Some((12, ANDROID_META_SHIFT)),
        '^' => Some((13, ANDROID_META_SHIFT)),
        '&' => Some((14, ANDROID_META_SHIFT)),
        '*' => Some((15, ANDROID_META_SHIFT)),
        '(' => Some((16, ANDROID_META_SHIFT)),
        ')' => Some((7, ANDROID_META_SHIFT)),
        _ => None,
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum TextDispatchPiece {
    Key(u32, u32),
    Text(String),
    Enter,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn split_text_for_remote(text: &str) -> Vec<TextDispatchPiece> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut distinct: Vec<char> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\n' => {
                if !buf.is_empty() {
                    out.push(TextDispatchPiece::Text(std::mem::take(&mut buf)));
                    distinct.clear();
                }
                out.push(TextDispatchPiece::Enter);
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if !buf.is_empty() {
                    out.push(TextDispatchPiece::Text(std::mem::take(&mut buf)));
                    distinct.clear();
                }
                out.push(TextDispatchPiece::Enter);
            }
            other => {
                if let Some((code, meta)) = ascii_char_to_android_key(other) {
                    if !buf.is_empty() {
                        out.push(TextDispatchPiece::Text(std::mem::take(&mut buf)));
                        distinct.clear();
                    }
                    out.push(TextDispatchPiece::Key(code, meta));
                } else {
                    let is_new_distinct = !distinct.contains(&other);
                    let exceeds_bytes = buf.len() + other.len_utf8() > MAX_TEXT_CHUNK_BYTES;
                    let exceeds_slots =
                        is_new_distinct && distinct.len() >= MAX_DISTINCT_NON_ASCII_CHARS;
                    if (exceeds_bytes || exceeds_slots) && !buf.is_empty() {
                        out.push(TextDispatchPiece::Text(std::mem::take(&mut buf)));
                        distinct.clear();
                    }
                    if !distinct.contains(&other) {
                        distinct.push(other);
                    }
                    buf.push(other);
                }
            }
        }
    }
    if !buf.is_empty() {
        out.push(TextDispatchPiece::Text(buf));
    }
    out
}

#[cfg(target_os = "android")]
mod android_impl {
    use super::*;
    use nsh::{
        ComponentContext, Components, NativeComponent,
        jni::{
            JNIEnv,
            objects::{GlobalRef, JObject, JObjectArray, JString, JValue},
        },
        proxy::{self, Proxy},
    };
    use nsh_core::JsonValue;
    use std::collections::HashSet;
    use std::ffi::{CString, c_char, c_void};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    // Ensure the leftcar_viewer crate is linked so its #[no_mangle] C ABI
    // entry points are always present in libnsh.so.
    #[allow(unused_imports)]
    use leftcar_viewer as _;

    #[link(name = "android")]
    unsafe extern "C" {
        fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
        fn ANativeWindow_release(window: *mut c_void);
    }

    unsafe extern "C" {
        fn leftcar_jni_start() -> *mut c_void;
        fn leftcar_jni_prepare_port(
            port: u16,
            host_c: *const c_char,
            transport_c: *const c_char,
            key: *const u8,
            key_len: usize,
        ) -> i32;
        fn leftcar_jni_cancel_prepared_port(port: u16) -> i32;
        fn leftcar_jni_attach_port_presentation(
            state: *mut c_void,
            instance_c: *const c_char,
            surface: *mut c_void,
            port: u16,
            host_c: *const c_char,
            width: u32,
            height: u32,
            fps: u32,
            balanced: bool,
        ) -> i32;
        fn leftcar_jni_rebind_port_presentation(
            state: *mut c_void,
            instance_c: *const c_char,
            surface: *mut c_void,
            port: u16,
            host_c: *const c_char,
            width: u32,
            height: u32,
            fps: u32,
            balanced: bool,
        ) -> i32;
        fn leftcar_jni_detach(state: *mut c_void, instance_c: *const c_char) -> i32;
        fn leftcar_jni_input_pointer(
            instance_c: *const c_char,
            action: u32,
            x: f32,
            y: f32,
            buttons: u32,
            action_button: u32,
            horizontal_scroll: f32,
            vertical_scroll: f32,
            pressure: f32,
        ) -> i32;
        fn leftcar_jni_input_key(
            instance_c: *const c_char,
            key_code: u32,
            scan_code: u32,
            meta_state: u32,
            down: bool,
            repeat: u32,
        ) -> i32;
        fn leftcar_jni_input_text(
            instance_c: *const c_char,
            data: *const u8,
            len: usize,
        ) -> i32;
        fn leftcar_jni_input_release_all(instance_c: *const c_char) -> i32;
        fn leftcar_jni_input_status(instance_c: *const c_char) -> i32;
        fn leftcar_jni_stream_stats(instance_c: *const c_char) -> i64;
    }

    #[derive(Copy, Clone)]
    struct SendStatePtr(*mut c_void);
    unsafe impl Send for SendStatePtr {}
    unsafe impl Sync for SendStatePtr {}

    static PROCESS_STATE: OnceLock<SendStatePtr> = OnceLock::new();

    fn process_state() -> *mut c_void {
        PROCESS_STATE
            .get_or_init(|| SendStatePtr(unsafe { leftcar_jni_start() }))
            .0
    }

    pub fn prepare_native_port(port: u16, host: &str, key: &[u8; 32]) -> Result<(), String> {
        let host_c = CString::new(host).map_err(|_| "Invalid host string".to_string())?;
        let transport_c = CString::new("udp").unwrap();
        let code = unsafe {
            leftcar_jni_prepare_port(
                port,
                host_c.as_ptr(),
                transport_c.as_ptr(),
                key.as_ptr(),
                key.len(),
            )
        };
        if code != 0 {
            return Err(format!("Native prepare_port failed on UDP {port} (code {code})"));
        }
        Ok(())
    }

    pub fn cancel_native_port(port: u16) {
        unsafe {
            let _ = leftcar_jni_cancel_prepared_port(port);
        }
    }

    pub fn detach_native_instance(instance_id: &str) {
        if let Ok(instance_c) = CString::new(instance_id) {
            unsafe {
                let _ = leftcar_jni_detach(process_state(), instance_c.as_ptr());
            }
        }
    }

    pub fn send_native_pointer(
        instance_id: &str,
        action: u32,
        x: f32,
        y: f32,
        buttons: u32,
        action_button: u32,
        hscroll: f32,
        vscroll: f32,
    ) -> i32 {
        let Ok(instance_c) = CString::new(instance_id) else {
            return 1;
        };
        unsafe {
            leftcar_jni_input_pointer(
                instance_c.as_ptr(),
                action,
                x,
                y,
                buttons,
                action_button,
                hscroll,
                vscroll,
                -1.0,
            )
        }
    }

    pub fn send_native_key(
        instance_id: &str,
        key_code: u32,
        scan_code: u32,
        meta_state: u32,
        down: bool,
        repeat: u32,
    ) -> i32 {
        let Ok(instance_c) = CString::new(instance_id) else {
            return 1;
        };
        unsafe {
            leftcar_jni_input_key(
                instance_c.as_ptr(),
                key_code,
                scan_code,
                meta_state,
                down,
                repeat,
            )
        }
    }

    pub fn send_native_text(instance_id: &str, text: &str) -> i32 {
        let Ok(instance_c) = CString::new(instance_id) else {
            return 1;
        };
        let mut last_rc = 0;
        let mut sent_non_ascii_chunks = 0usize;
        for piece in split_text_for_remote(text) {
            match piece {
                TextDispatchPiece::Key(code, meta) => {
                    let rc1 = send_native_key(instance_id, code, 0, meta, true, 0);
                    let rc2 = send_native_key(instance_id, code, 0, meta, false, 0);
                    if rc1 != 0 {
                        last_rc = rc1;
                    } else if rc2 != 0 {
                        last_rc = rc2;
                    }
                }
                TextDispatchPiece::Text(chunk) => {
                    if sent_non_ascii_chunks > 0 {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    let bytes = chunk.as_bytes();
                    let rc = unsafe {
                        leftcar_jni_input_text(instance_c.as_ptr(), bytes.as_ptr(), bytes.len())
                    };
                    sent_non_ascii_chunks += 1;
                    if rc != 0 {
                        last_rc = rc;
                    }
                }
                TextDispatchPiece::Enter => {
                    let rc1 = send_native_key(instance_id, ANDROID_KEYCODE_ENTER, 0, 0, true, 0);
                    let rc2 = send_native_key(instance_id, ANDROID_KEYCODE_ENTER, 0, 0, false, 0);
                    if rc1 != 0 {
                        last_rc = rc1;
                    } else if rc2 != 0 {
                        last_rc = rc2;
                    }
                }
            }
        }
        last_rc
    }

    pub fn release_native_input(instance_id: &str) -> i32 {
        let Ok(instance_c) = CString::new(instance_id) else {
            return 1;
        };
        unsafe { leftcar_jni_input_release_all(instance_c.as_ptr()) }
    }

    pub fn read_native_stats(instance_id: &str) -> StreamStatsView {
        let Ok(instance_c) = CString::new(instance_id) else {
            return StreamStatsView {
                alive: false,
                rendered_frames: 0,
                stale_skips: 0,
                input_drops: 0,
                gaps: 0,
                feed_ms: 0,
                input_status: -1,
            };
        };
        let packed = unsafe { leftcar_jni_stream_stats(instance_c.as_ptr()) };
        let input_status = unsafe { leftcar_jni_input_status(instance_c.as_ptr()) };
        if packed < 0 {
            return StreamStatsView {
                alive: false,
                rendered_frames: 0,
                stale_skips: 0,
                input_drops: 0,
                gaps: 0,
                feed_ms: 0,
                input_status,
            };
        }
        let u = packed as u64;
        StreamStatsView {
            alive: true,
            rendered_frames: (u & ((1 << 28) - 1)) as u32,
            stale_skips: ((u >> 28) & 0x0fff) as u32,
            input_drops: ((u >> 40) & 0xff) as u32,
            gaps: ((u >> 48) & 0xff) as u32,
            feed_ms: ((u >> 56) & 0xff) as u32,
            input_status,
        }
    }

    fn release_java_surface(ctx: &ComponentContext, surface: Option<GlobalRef>) {
        if let Some(surface_ref) = surface {
            let _ = ctx.with_env(|env| {
                let _ = env.call_method(surface_ref.as_obj(), "release", "()V", &[]);
                Ok(())
            });
        }
    }

    fn boxed_bool(env: &mut JNIEnv<'_>, value: bool) -> nsh::jni::errors::Result<GlobalRef> {
        let obj = env
            .call_static_method(
                "java/lang/Boolean",
                "valueOf",
                "(Z)Ljava/lang/Boolean;",
                &[JValue::Bool(u8::from(value))],
            )?
            .l()?;
        env.new_global_ref(obj)
    }

    fn normalized_view_xy(
        env: &mut JNIEnv<'_>,
        view: &JObject<'_>,
        event: &JObject<'_>,
    ) -> nsh::jni::errors::Result<(f32, f32)> {
        let w = env.call_method(view, "getWidth", "()I", &[])?.i()?.max(1) as f32;
        let h = env.call_method(view, "getHeight", "()I", &[])?.i()?.max(1) as f32;
        let x = env.call_method(event, "getX", "()F", &[])?.f()?;
        let y = env.call_method(event, "getY", "()F", &[])?.f()?;
        Ok(((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0)))
    }

    fn sync_button_mask(
        inst: &str,
        x: f32,
        y: f32,
        prev_mask: u32,
        next_mask: u32,
    ) {
        let released = prev_mask & !next_mask;
        let pressed = next_mask & !prev_mask;
        for bit in [1u32, 2, 4, 8, 16] {
            if (released & bit) != 0 {
                send_native_pointer(inst, 3, x, y, next_mask, bit, 0.0, 0.0);
            }
        }
        for bit in [1u32, 2, 4, 8, 16] {
            if (pressed & bit) != 0 {
                send_native_pointer(inst, 2, x, y, next_mask, bit, 0.0, 0.0);
            }
        }
    }

    struct SharedInputState {
        instance_id: Mutex<Option<String>>,
        right_click_mode: AtomicBool,
        pressed_buttons: AtomicU32,
        text_path_down_keys: Mutex<HashSet<i32>>,
    }

    fn request_view_focus_deferred(env: &mut JNIEnv<'_>, view: &GlobalRef) -> Option<Proxy> {
        let _ = env.call_method(view.as_obj(), "requestFocus", "()Z", &[]);
        let target = view.clone();
        let runnable = proxy::implement(env, &["java.lang.Runnable"], move |env, method, _| {
            if method == "run" {
                let _ = env.call_method(target.as_obj(), "requestFocus", "()Z", &[]);
            }
            Ok(None)
        })
        .ok()?;
        let _ = env.call_method(
            view.as_obj(),
            "postDelayed",
            "(Ljava/lang/Runnable;J)Z",
            &[JValue::Object(runnable.as_obj()), JValue::Long(80)],
        );
        Some(runnable)
    }

    struct StreamSurfaceComponent {
        view: GlobalRef,
        context: ComponentContext,
        instance_id: Option<String>,
        host: Option<String>,
        port: u16,
        width: u32,
        height: u32,
        fps: u32,
        attached_instance: Option<String>,
        stop_flag: Arc<AtomicBool>,
        input_state: Arc<SharedInputState>,
        _key_proxy: Option<Proxy>,
        _motion_proxy: Option<Proxy>,
        _touch_proxy: Option<Proxy>,
        _focus_proxy: Option<Proxy>,
    }

    impl StreamSurfaceComponent {
        fn maybe_start_attach(&mut self) {
            let (Some(instance_id), Some(host)) = (self.instance_id.clone(), self.host.clone())
            else {
                return;
            };
            if self.port == 0 || self.attached_instance.as_deref() == Some(instance_id.as_str()) {
                return;
            }
            self.stop_flag.store(true, Ordering::SeqCst);
            if let Some(prev) = self.attached_instance.take() {
                detach_native_instance(&prev);
            }
            let stop = Arc::new(AtomicBool::new(false));
            self.stop_flag = stop.clone();
            self.attached_instance = Some(instance_id.clone());

            let view = self.view.clone();
            let ctx = self.context.clone();
            let port = self.port;
            let width = self.width.max(1);
            let height = self.height.max(1);
            let fps = self.fps.clamp(1, 90);

            std::thread::Builder::new()
                .name("leftcar-surface-attach".into())
                .spawn(move || {
                    let mut held_surface: Option<GlobalRef> = None;
                    let mut held_texture: Option<GlobalRef> = None;
                    let mut initial_attached = false;
                    let mut was_unavailable = false;

                    while !stop.load(Ordering::SeqCst) {
                        let poll = ctx.with_env(|env| -> nsh::jni::errors::Result<()> {
                            let available = env
                                .call_method(view.as_obj(), "isAvailable", "()Z", &[])?
                                .z()?;
                            if !available {
                                if initial_attached && !was_unavailable {
                                    was_unavailable = true;
                                    held_texture = None;
                                    if let Some(old_s) = held_surface.take() {
                                        let _ = env.call_method(
                                            old_s.as_obj(),
                                            "release",
                                            "()V",
                                            &[],
                                        );
                                    }
                                }
                                return Ok(());
                            }

                            let st = env
                                .call_method(
                                    view.as_obj(),
                                    "getSurfaceTexture",
                                    "()Landroid/graphics/SurfaceTexture;",
                                    &[],
                                )?
                                .l()?;
                            if st.is_null() {
                                return Ok(());
                            }

                            let same_texture = held_texture
                                .as_ref()
                                .and_then(|prev| env.is_same_object(&st, prev.as_obj()).ok())
                                .unwrap_or(false);
                            if initial_attached && same_texture && !was_unavailable {
                                return Ok(());
                            }

                            let surface_obj = env.new_object(
                                "android/view/Surface",
                                "(Landroid/graphics/SurfaceTexture;)V",
                                &[JValue::Object(&st)],
                            )?;
                            let valid = env
                                .call_method(&surface_obj, "isValid", "()Z", &[])?
                                .z()?;
                            if !valid {
                                let _ = env.call_method(&surface_obj, "release", "()V", &[]);
                                return Ok(());
                            }

                            let window = unsafe {
                                ANativeWindow_fromSurface(
                                    env.get_raw() as *mut c_void,
                                    surface_obj.as_raw() as *mut c_void,
                                )
                            };
                            if window.is_null() {
                                let _ = env.call_method(&surface_obj, "release", "()V", &[]);
                                return Ok(());
                            }

                            let Ok(inst_c) = CString::new(instance_id.as_str()) else {
                                unsafe { ANativeWindow_release(window) };
                                let _ = env.call_method(&surface_obj, "release", "()V", &[]);
                                return Ok(());
                            };
                            let Ok(host_c) = CString::new(host.as_str()) else {
                                unsafe { ANativeWindow_release(window) };
                                let _ = env.call_method(&surface_obj, "release", "()V", &[]);
                                return Ok(());
                            };

                            let resuming = initial_attached;
                            let prev_alive = resuming
                                && unsafe { leftcar_jni_stream_stats(inst_c.as_ptr()) } >= 0;

                            if resuming && !prev_alive {
                                unsafe { ANativeWindow_release(window) };
                                let _ = env.call_method(&surface_obj, "release", "()V", &[]);
                                held_texture = Some(env.new_global_ref(&st)?);
                                was_unavailable = false;
                                ctx.emit(
                                    "surfaceResumed",
                                    serde_json::json!({
                                        "instanceId": instance_id,
                                        "alive": false
                                    }),
                                );
                                return Ok(());
                            }

                            let rc = unsafe {
                                if prev_alive {
                                    leftcar_jni_rebind_port_presentation(
                                        process_state(),
                                        inst_c.as_ptr(),
                                        window,
                                        port,
                                        host_c.as_ptr(),
                                        width,
                                        height,
                                        fps,
                                        false,
                                    )
                                } else {
                                    leftcar_jni_attach_port_presentation(
                                        process_state(),
                                        inst_c.as_ptr(),
                                        window,
                                        port,
                                        host_c.as_ptr(),
                                        width,
                                        height,
                                        fps,
                                        false,
                                    )
                                }
                            };

                            if rc != 0 {
                                unsafe { ANativeWindow_release(window) };
                                let _ = env.call_method(&surface_obj, "release", "()V", &[]);
                                if resuming {
                                    ctx.emit(
                                        "surfaceResumed",
                                        serde_json::json!({
                                            "instanceId": instance_id,
                                            "alive": false
                                        }),
                                    );
                                } else {
                                    ctx.emit(
                                        "error",
                                        serde_json::json!({
                                            "code": rc,
                                            "message": format!("attach_port failed ({rc})")
                                        }),
                                    );
                                }
                                return Ok(());
                            }

                            let old_surface = held_surface.replace(env.new_global_ref(&surface_obj)?);
                            if let Some(old_s) = old_surface {
                                let _ = env.call_method(old_s.as_obj(), "release", "()V", &[]);
                            }
                            held_texture = Some(env.new_global_ref(&st)?);
                            initial_attached = true;
                            was_unavailable = false;
                            if resuming {
                                ctx.emit(
                                    "surfaceResumed",
                                    serde_json::json!({
                                        "instanceId": instance_id,
                                        "alive": true
                                    }),
                                );
                            } else {
                                ctx.emit(
                                    "attached",
                                    serde_json::json!({ "instanceId": instance_id }),
                                );
                            }
                            Ok(())
                        });
                        let _ = poll;
                        std::thread::sleep(Duration::from_millis(if initial_attached { 200 } else { 25 }));
                    }

                    release_java_surface(&ctx, held_surface);
                })
                .ok();
        }
    }

    impl NativeComponent for StreamSurfaceComponent {
        fn view(&self) -> &GlobalRef {
            &self.view
        }

        fn set_prop(&mut self, env: &mut JNIEnv<'_>, name: &str, value: Option<&JsonValue>) {
            match name {
                "instanceId" => {
                    let next = value.and_then(JsonValue::as_str).map(str::to_string);
                    *self
                        .input_state
                        .instance_id
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = next.clone();
                    self.instance_id = next;
                }
                "host" => {
                    self.host = value.and_then(JsonValue::as_str).map(str::to_string);
                }
                "port" => {
                    self.port = value.and_then(JsonValue::as_u64).unwrap_or(0) as u16;
                }
                "width" => {
                    self.width = value.and_then(JsonValue::as_u64).unwrap_or(1920) as u32;
                }
                "height" => {
                    self.height = value.and_then(JsonValue::as_u64).unwrap_or(1080) as u32;
                }
                "fps" => {
                    self.fps = value.and_then(JsonValue::as_u64).unwrap_or(60) as u32;
                }
                "rightClickMode" => {
                    self.input_state
                        .right_click_mode
                        .store(value.and_then(JsonValue::as_bool).unwrap_or(false), Ordering::SeqCst);
                    return;
                }
                "focusSeq" => {
                    if value.and_then(JsonValue::as_u64).unwrap_or(0) > 0 {
                        self._focus_proxy = request_view_focus_deferred(env, &self.view);
                    }
                    return;
                }
                _ => return,
            }
            self.maybe_start_attach();
        }

        fn destroy(&mut self, env: &mut JNIEnv<'_>) {
            let null = JObject::null();
            let _ = env.call_method(
                self.view.as_obj(),
                "setOnKeyListener",
                "(Landroid/view/View$OnKeyListener;)V",
                &[JValue::Object(&null)],
            );
            let _ = env.call_method(
                self.view.as_obj(),
                "setOnGenericMotionListener",
                "(Landroid/view/View$OnGenericMotionListener;)V",
                &[JValue::Object(&null)],
            );
            let _ = env.call_method(
                self.view.as_obj(),
                "setOnTouchListener",
                "(Landroid/view/View$OnTouchListener;)V",
                &[JValue::Object(&null)],
            );
            self._key_proxy = None;
            self._motion_proxy = None;
            self._touch_proxy = None;
            self._focus_proxy = None;
            self.stop_flag.store(true, Ordering::SeqCst);
            if let Some(inst) = self.attached_instance.take() {
                release_native_input(&inst);
                detach_native_instance(&inst);
            }
        }
    }

    pub fn register(components: &Components) {
        components.register(
            "leftcar.streamSurface",
            Rc::new(|context: ComponentContext| -> Box<dyn NativeComponent> {
                let input_state = Arc::new(SharedInputState {
                    instance_id: Mutex::new(None),
                    right_click_mode: AtomicBool::new(false),
                    pressed_buttons: AtomicU32::new(0),
                    text_path_down_keys: Mutex::new(HashSet::new()),
                });

                let mut key_proxy: Option<Proxy> = None;
                let mut motion_proxy: Option<Proxy> = None;
                let mut touch_proxy: Option<Proxy> = None;

                let view = context
                    .with_env(|env| {
                        let tv = env.new_object(
                            "android/view/TextureView",
                            "(Landroid/content/Context;)V",
                            &[JValue::Object(context.android_context().as_obj())],
                        )?;
                        let _ = env.call_method(&tv, "setOpaque", "(Z)V", &[JValue::Bool(1)]);
                        let _ = env.call_method(&tv, "setKeepScreenOn", "(Z)V", &[JValue::Bool(1)]);
                        let _ = env.call_method(&tv, "setFocusable", "(Z)V", &[JValue::Bool(1)]);
                        let _ = env.call_method(
                            &tv,
                            "setFocusableInTouchMode",
                            "(Z)V",
                            &[JValue::Bool(1)],
                        );

                        let key_state = input_state.clone();
                        if let Ok(kp) = proxy::implement(
                            env,
                            &["android.view.View$OnKeyListener"],
                            move |env, method, args: &JObjectArray<'_>| {
                                if method != "onKey" {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let inst = key_state
                                    .instance_id
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clone();
                                let Some(inst) = inst else {
                                    return Ok(Some(boxed_bool(env, false)?));
                                };
                                let event = env.get_object_array_element(args, 2)?;
                                if event.is_null() {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let key_code = env
                                    .call_method(&event, "getKeyCode", "()I", &[])?
                                    .i()?;
                                let source = env
                                    .call_method(&event, "getSource", "()I", &[])?
                                    .i()?;
                                // Consume mouse Back button so side-button clicks do not close the stream.
                                if key_code == 4 && (source & 0x2002) == 0x2002 {
                                    return Ok(Some(boxed_bool(env, true)?));
                                }
                                if !is_remote_android_key(key_code) {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let action = env
                                    .call_method(&event, "getAction", "()I", &[])?
                                    .i()?;
                                let scan_code = env
                                    .call_method(&event, "getScanCode", "()I", &[])?
                                    .i()?
                                    .max(0) as u32;
                                let meta_state_i32 = env
                                    .call_method(&event, "getMetaState", "()I", &[])?
                                    .i()?;
                                let meta_state = meta_state_i32.max(0) as u32;
                                let repeat = env
                                    .call_method(&event, "getRepeatCount", "()I", &[])?
                                    .i()?
                                    .max(0) as u32;

                                match action {
                                    0 => {
                                        if key_code > 0 {
                                            let unicode = env
                                                .call_method(&event, "getUnicodeChar", "()I", &[])?
                                                .i()?;
                                            if let Some(ch) = non_us_printable_char(
                                                key_code,
                                                meta_state_i32,
                                                unicode,
                                            ) {
                                                let mut buf = [0u8; 4];
                                                send_native_text(&inst, ch.encode_utf8(&mut buf));
                                                key_state
                                                    .text_path_down_keys
                                                    .lock()
                                                    .unwrap_or_else(|e| e.into_inner())
                                                    .insert(key_code);
                                                return Ok(Some(boxed_bool(env, true)?));
                                            }
                                            send_native_key(
                                                &inst,
                                                key_code as u32,
                                                scan_code,
                                                meta_state,
                                                true,
                                                repeat,
                                            );
                                            return Ok(Some(boxed_bool(env, true)?));
                                        }
                                    }
                                    1 => {
                                        if key_state
                                            .text_path_down_keys
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner())
                                            .remove(&key_code)
                                        {
                                            return Ok(Some(boxed_bool(env, true)?));
                                        }
                                        if key_code > 0 {
                                            send_native_key(
                                                &inst,
                                                key_code as u32,
                                                scan_code,
                                                meta_state,
                                                false,
                                                0,
                                            );
                                            return Ok(Some(boxed_bool(env, true)?));
                                        }
                                    }
                                    2 => {
                                        let chars = env
                                            .call_method(
                                                &event,
                                                "getCharacters",
                                                "()Ljava/lang/String;",
                                                &[],
                                            )?
                                            .l()?;
                                        if !chars.is_null() {
                                            let jstr = JString::from(chars);
                                            if let Ok(text) = env.get_string(&jstr) {
                                                let s: String = text.into();
                                                if !s.is_empty() {
                                                    send_native_text(&inst, &s);
                                                    return Ok(Some(boxed_bool(env, true)?));
                                                }
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                                Ok(Some(boxed_bool(env, false)?))
                            },
                        ) {
                            let _ = env.call_method(
                                &tv,
                                "setOnKeyListener",
                                "(Landroid/view/View$OnKeyListener;)V",
                                &[JValue::Object(kp.as_obj())],
                            );
                            key_proxy = Some(kp);
                        }

                        let motion_state = input_state.clone();
                        if let Ok(mp) = proxy::implement(
                            env,
                            &["android.view.View$OnGenericMotionListener"],
                            move |env, method, args: &JObjectArray<'_>| {
                                if method != "onGenericMotion" {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let inst = motion_state
                                    .instance_id
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clone();
                                let Some(inst) = inst else {
                                    return Ok(Some(boxed_bool(env, false)?));
                                };
                                let view_obj = env.get_object_array_element(args, 0)?;
                                let event = env.get_object_array_element(args, 1)?;
                                if view_obj.is_null() || event.is_null() {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let action = env
                                    .call_method(&event, "getActionMasked", "()I", &[])?
                                    .i()?;
                                let (nx, ny) = normalized_view_xy(env, &view_obj, &event)?;
                                let buttons = env
                                    .call_method(&event, "getButtonState", "()I", &[])?
                                    .i()?
                                    .max(0) as u32;
                                match action {
                                    // ACTION_HOVER_MOVE (7), ACTION_HOVER_ENTER (9), ACTION_HOVER_EXIT (10)
                                    7 | 9 | 10 => {
                                        send_native_pointer(&inst, 1, nx, ny, buttons, 0, 0.0, 0.0);
                                        return Ok(Some(boxed_bool(env, true)?));
                                    }
                                    // ACTION_SCROLL (8): AXIS_VSCROLL=9, AXIS_HSCROLL=10
                                    8 => {
                                        let hscroll = env
                                            .call_method(
                                                &event,
                                                "getAxisValue",
                                                "(I)F",
                                                &[JValue::Int(10)],
                                            )?
                                            .f()?;
                                        let vscroll = env
                                            .call_method(
                                                &event,
                                                "getAxisValue",
                                                "(I)F",
                                                &[JValue::Int(9)],
                                            )?
                                            .f()?;
                                        send_native_pointer(
                                            &inst, 4, nx, ny, buttons, 0, hscroll, vscroll,
                                        );
                                        return Ok(Some(boxed_bool(env, true)?));
                                    }
                                    // ACTION_BUTTON_PRESS (11) / ACTION_BUTTON_RELEASE (12)
                                    11 | 12 => {
                                        let prev = motion_state
                                            .pressed_buttons
                                            .swap(buttons, Ordering::SeqCst);
                                        send_native_pointer(&inst, 1, nx, ny, prev, 0, 0.0, 0.0);
                                        sync_button_mask(&inst, nx, ny, prev, buttons);
                                        return Ok(Some(boxed_bool(env, true)?));
                                    }
                                    _ => {}
                                }
                                Ok(Some(boxed_bool(env, false)?))
                            },
                        ) {
                            let _ = env.call_method(
                                &tv,
                                "setOnGenericMotionListener",
                                "(Landroid/view/View$OnGenericMotionListener;)V",
                                &[JValue::Object(mp.as_obj())],
                            );
                            motion_proxy = Some(mp);
                        }

                        let touch_state = input_state.clone();
                        let touch_ctx = context.clone();
                        if let Ok(tp) = proxy::implement(
                            env,
                            &["android.view.View$OnTouchListener"],
                            move |env, method, args: &JObjectArray<'_>| {
                                if method != "onTouch" {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let inst = touch_state
                                    .instance_id
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clone();
                                let Some(inst) = inst else {
                                    return Ok(Some(boxed_bool(env, false)?));
                                };
                                let view_obj = env.get_object_array_element(args, 0)?;
                                let event = env.get_object_array_element(args, 1)?;
                                if view_obj.is_null() || event.is_null() {
                                    return Ok(Some(boxed_bool(env, false)?));
                                }
                                let action = env
                                    .call_method(&event, "getActionMasked", "()I", &[])?
                                    .i()?;
                                let (nx, ny) = normalized_view_xy(env, &view_obj, &event)?;
                                let raw_buttons = env
                                    .call_method(&event, "getButtonState", "()I", &[])?
                                    .i()?
                                    .max(0) as u32;

                                match action {
                                    // ACTION_DOWN (0)
                                    0 => {
                                        let _ = env.call_method(&view_obj, "requestFocus", "()Z", &[]);
                                        let next_mask = if raw_buttons != 0 {
                                            raw_buttons
                                        } else if touch_state.right_click_mode.swap(false, Ordering::SeqCst) {
                                            touch_ctx.emit("rightClickConsumed", serde_json::json!({}));
                                            2
                                        } else {
                                            1
                                        };
                                        let prev = touch_state
                                            .pressed_buttons
                                            .swap(next_mask, Ordering::SeqCst);
                                        send_native_pointer(&inst, 1, nx, ny, prev, 0, 0.0, 0.0);
                                        sync_button_mask(&inst, nx, ny, prev, next_mask);
                                        return Ok(Some(boxed_bool(env, true)?));
                                    }
                                    // ACTION_MOVE (2)
                                    2 => {
                                        let mask = if raw_buttons != 0 {
                                            let prev = touch_state
                                                .pressed_buttons
                                                .swap(raw_buttons, Ordering::SeqCst);
                                            if prev != raw_buttons {
                                                sync_button_mask(&inst, nx, ny, prev, raw_buttons);
                                            }
                                            raw_buttons
                                        } else {
                                            touch_state.pressed_buttons.load(Ordering::SeqCst)
                                        };
                                        send_native_pointer(&inst, 1, nx, ny, mask, 0, 0.0, 0.0);
                                        return Ok(Some(boxed_bool(env, true)?));
                                    }
                                    // ACTION_UP (1) / ACTION_CANCEL (3)
                                    1 | 3 => {
                                        let prev = touch_state
                                            .pressed_buttons
                                            .swap(0, Ordering::SeqCst);
                                        sync_button_mask(&inst, nx, ny, prev, 0);
                                        return Ok(Some(boxed_bool(env, true)?));
                                    }
                                    _ => {}
                                }
                                Ok(Some(boxed_bool(env, false)?))
                            },
                        ) {
                            let _ = env.call_method(
                                &tv,
                                "setOnTouchListener",
                                "(Landroid/view/View$OnTouchListener;)V",
                                &[JValue::Object(tp.as_obj())],
                            );
                            touch_proxy = Some(tp);
                        }

                        let _ = env.call_method(&tv, "requestFocus", "()Z", &[]);
                        env.new_global_ref(tv)
                    })
                    .unwrap_or_else(|_| context.android_context().clone());
                Box::new(StreamSurfaceComponent {
                    view,
                    context,
                    instance_id: None,
                    host: None,
                    port: 0,
                    width: 1920,
                    height: 1080,
                    fps: 60,
                    attached_instance: None,
                    stop_flag: Arc::new(AtomicBool::new(false)),
                    input_state,
                    _key_proxy: key_proxy,
                    _motion_proxy: motion_proxy,
                    _touch_proxy: touch_proxy,
                    _focus_proxy: None,
                })
            }),
        );
    }
}

#[cfg(target_os = "android")]
pub fn register_android_components(components: &nsh::Components) {
    android_impl::register(components);
}

#[allow(clippy::too_many_arguments)]
pub fn start_stream_session(
    data_dir: &Path,
    host: &str,
    control_port: u16,
    source_id: Option<String>,
    source_index: u32,
    width: u32,
    height: u32,
    fps: u32,
    capture_backend: Option<String>,
) -> Result<StreamLaunchView, String> {
    let media_key = generate_media_key()?;
    let media_key_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(media_key);
    let viewer_port = pick_available_udp_port()?;

    #[cfg(target_os = "android")]
    android_impl::prepare_native_port(viewer_port, host, &media_key)?;

    let mut start_args = serde_json::json!({
        "sourceIndex": source_index,
        "viewerPort": viewer_port,
        "width": width,
        "height": height,
        "fps": fps,
        "mediaTransport": "udp",
        "encoderExperiment": "auto",
        "mediaKey": media_key_b64,
    });
    if let Some(backend) = capture_backend.filter(|b| !b.trim().is_empty()) {
        start_args["captureBackend"] = serde_json::Value::String(backend);
    }
    if let Some(sid) = source_id.filter(|s| !s.trim().is_empty()) {
        start_args["sourceId"] = serde_json::Value::String(sid);
    }

    let ports = crate::build_ports(data_dir);
    let session = ControlSession::new(ports);
    let selection = session.begin_host_selection();
    let cancel = CancelToken::new();
    let client = match session.connect_host(host, control_port, Some(selection), Some(cancel)) {
        Ok(c) => c,
        Err(err) => {
            #[cfg(target_os = "android")]
            android_impl::cancel_native_port(viewer_port);
            return Err(err.to_string());
        }
    };

    let started = match client.request("startStream", Some(&start_args), None) {
        Ok(val) => val,
        Err(err) => {
            session.disconnect_host(None);
            #[cfg(target_os = "android")]
            android_impl::cancel_native_port(viewer_port);
            return Err(err.to_string());
        }
    };
    session.disconnect_host(None);

    let session_id = started
        .get("session")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("startStream missing session id: {started}"))? as u32;
    let out_w = started
        .get("width")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(width);
    let out_h = started
        .get("height")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(height);
    let out_fps = started
        .get("fps")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(fps);

    Ok(StreamLaunchView {
        session_id,
        instance_id: format!("src-{viewer_port}"),
        port: viewer_port,
        host: host.to_string(),
        width: out_w,
        height: out_h,
        fps: out_fps,
    })
}

pub fn stop_stream_session(
    data_dir: &Path,
    host: &str,
    control_port: u16,
    session_id: u32,
    instance_id: &str,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    android_impl::detach_native_instance(instance_id);
    #[cfg(not(target_os = "android"))]
    let _ = instance_id;

    let ports = crate::build_ports(data_dir);
    let session = ControlSession::new(ports);
    let selection = session.begin_host_selection();
    let cancel = CancelToken::new();
    if let Ok(client) = session.connect_host(host, control_port, Some(selection), Some(cancel)) {
        let args = serde_json::json!({ "session": session_id });
        let _ = client.request("stopStream", Some(&args), None);
        session.disconnect_host(None);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn send_pointer_event(
    instance_id: &str,
    action: u32,
    x: f32,
    y: f32,
    buttons: u32,
    action_button: u32,
    hscroll: f32,
    vscroll: f32,
) -> i32 {
    #[cfg(target_os = "android")]
    {
        android_impl::send_native_pointer(
            instance_id,
            action,
            x,
            y,
            buttons,
            action_button,
            hscroll,
            vscroll,
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (instance_id, action, x, y, buttons, action_button, hscroll, vscroll);
        0
    }
}

pub fn send_key_event(
    instance_id: &str,
    key_code: u32,
    scan_code: u32,
    meta_state: u32,
    down: bool,
    repeat: u32,
) -> i32 {
    #[cfg(target_os = "android")]
    {
        android_impl::send_native_key(instance_id, key_code, scan_code, meta_state, down, repeat)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (instance_id, key_code, scan_code, meta_state, down, repeat);
        0
    }
}

pub fn send_text_event(instance_id: &str, text: &str) -> i32 {
    #[cfg(target_os = "android")]
    {
        android_impl::send_native_text(instance_id, text)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (instance_id, text);
        0
    }
}

pub fn release_input_event(instance_id: &str) -> i32 {
    #[cfg(target_os = "android")]
    {
        android_impl::release_native_input(instance_id)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = instance_id;
        0
    }
}

pub fn read_stream_stats(instance_id: &str) -> StreamStatsView {
    #[cfg(target_os = "android")]
    {
        android_impl::read_native_stats(instance_id)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = instance_id;
        StreamStatsView {
            alive: true,
            rendered_frames: 0,
            stale_skips: 0,
            input_drops: 0,
            gaps: 0,
            feed_ms: 0,
            input_status: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_system_keys_and_detects_non_us_hardware_chars() {
        assert!(!is_remote_android_key(3)); // HOME
        assert!(!is_remote_android_key(4)); // BACK
        assert!(!is_remote_android_key(24)); // VOLUME_UP
        assert!(is_remote_android_key(29)); // KEYCODE_A
        assert!(is_remote_android_key(61)); // KEYCODE_TAB
        assert!(is_remote_android_key(111)); // KEYCODE_ESCAPE

        // US 'a' on KEYCODE_A uses physical key path (returns None).
        assert_eq!(non_us_printable_char(29, 0, 'a' as i32), None);
        // Korean 'ㅁ' on KEYCODE_A uses text path (returns Some('ㅁ')).
        assert_eq!(non_us_printable_char(29, 0, 'ㅁ' as i32), Some('ㅁ'));
        // Ctrl+A stays on physical key path even if unicode differs.
        assert_eq!(non_us_printable_char(29, 0x1000, 'ㅁ' as i32), None);
    }

    #[test]
    fn splits_long_utf8_text_and_newlines_cleanly() {
        let pieces = split_text_for_remote("hi!\r\n안녕\nA");
        assert_eq!(
            pieces,
            vec![
                TextDispatchPiece::Key(36, 0),                  // h
                TextDispatchPiece::Key(37, 0),                  // i
                TextDispatchPiece::Key(8, ANDROID_META_SHIFT),  // !
                TextDispatchPiece::Enter,
                TextDispatchPiece::Text("안녕".into()),
                TextDispatchPiece::Enter,
                TextDispatchPiece::Key(29, ANDROID_META_SHIFT), // A
            ]
        );

        let distinct_ko = "가나다라마바사아자차카타"; // 12 distinct Hangul chars -> 2 chunks of 6
        let chunked = split_text_for_remote(distinct_ko);
        assert_eq!(
            chunked,
            vec![
                TextDispatchPiece::Text("가나다라마바".into()),
                TextDispatchPiece::Text("사아자차카타".into()),
            ]
        );
    }
}
