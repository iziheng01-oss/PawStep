use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tiny_skia::{Color, Pixmap, Transform};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromPoint, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DEVMODEW, DIB_RGB_COLORS,
    ENUM_CURRENT_SETTINGS, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, VK_LBUTTON, VK_MENU,
};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NOTIFYICONDATAW, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
     CallNextHookEx, ChangeWindowMessageFilterEx, CopyIcon, CreateIconIndirect,
     CreateWindowExW, DefWindowProcW, DestroyIcon,  DestroyWindow,
    DispatchMessageW, GetCursorInfo, GetCursorPos, GetSystemMetrics, GetWindowLongW, IsWindow,
    LoadCursorW, MsgWaitForMultipleObjectsEx, PeekMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetCursor, SetSystemCursor, SetWindowLongW, SetWindowPos,
    SetWindowsHookExW, ShowWindow, SystemParametersInfoW, TranslateMessage, UnhookWindowsHookEx,
    CURSORINFO, GWL_EXSTYLE, HC_ACTION, HCURSOR, HHOOK, HICON, HWND_TOPMOST, ICONINFO,
    IDC_APPSTARTING, IDC_ARROW, IDC_WAIT, MSG, MSGFLT_ALLOW,
    MSLLHOOKSTRUCT, MWMO_INPUTAVAILABLE, OCR_HAND, OCR_NORMAL, PM_REMOVE, QS_ALLINPUT,
    RI_MOUSE_HWHEEL, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP,
    RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_WHEEL, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SPIF_SENDCHANGE, SPI_SETCURSORS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
      ULW_ALPHA, UpdateLayeredWindow, WH_MOUSE_LL, WM_APP, WM_DESTROY,
    WM_ENDSESSION, WM_HOTKEY, WM_INPUT, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_QUERYENDSESSION, WM_QUIT, WM_RBUTTONUP, WM_SETCURSOR,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::clips::ClipId;
use crate::config::{AppConfig, CursorMode, WorkMode};
use crate::contracts::{Point, World};
use crate::controller::{CatController, ControllerEvent, PawSide};
use crate::render::{
    draw_away_dot_centered, draw_click_ripples, render_tray_icon, CatRenderer, ClickRipple,
    DrawOpts, ANCHOR_X, ANCHOR_Y, CANVAS_H, CANVAS_W,
};
use crate::rig::CoatKind;
use crate::sound::{AudioCategory, AudioEngine, LoopId, SfxId};

/// Reference desktop scale from `cat-cursor-xi.vercel.app` (`1.16` at 100% DPI).
const BASE_RENDER_SCALE: f32 = 1.16;

const WM_TRAYICON: u32 = WM_APP + 1;
static REST_KEY:AtomicBool=AtomicBool::new(false);
#[path="duty.rs"] mod duty;
use duty::{Duty,Phase};

// Tray Menu Command IDs
const CMD_COAT_BLACK: u32 = 101;
const CMD_COAT_ORANGE: u32 = 102;

const CMD_SCALE_075: u32 = 201;
const CMD_SCALE_100: u32 = 202;
const CMD_SCALE_135: u32 = 203;
const CMD_SCALE_175: u32 = 204;

const CMD_MODE_DOT: u32 = 301;
const CMD_MODE_HIDE: u32 = 302;
const CMD_MODE_FOLLOW: u32 = 303;

const CMD_TOGGLE_RIPPLE: u32 = 401;
const CMD_TOGGLE_SOUND: u32 = 402;
const CMD_TOGGLE_FULLSCREEN: u32 = 403;
const CMD_TOGGLE_BONES: u32 = 404;
const CMD_TOGGLE_AUTOSTART: u32 = 405;

const CMD_ACT_WALK: u32 = 501;
const CMD_ACT_RUN: u32 = 502;
const CMD_ACT_PAW_L: u32 = 503;
const CMD_ACT_PAW_R: u32 = 504;
const CMD_ACT_PAW_BOTH: u32 = 505;
const CMD_ACT_STRETCH: u32 = 506;
const CMD_ACT_ROLL: u32 = 507;
const CMD_ACT_MEOW: u32 = 508;
const CMD_ACT_PURR: u32 = 509;
const CMD_ACT_SPINFALL: u32 = 510;
const CMD_ACT_LOADING: u32 = 511;
const CMD_ACT_SLEEP: u32 = 512;
const CMD_ACT_WAKE: u32 = 513;

const CMD_TOGGLE_PAUSE: u32 = 601;
const CMD_QUIT: u32 = 999;

/// Lock-free flags bridged between `wnd_proc` and the main loop.
static CURSOR_REPLACED: AtomicBool = AtomicBool::new(false);
static OPEN_SETTINGS:AtomicBool=AtomicBool::new(false);
static PENDING_TRAY_MENU: AtomicBool = AtomicBool::new(false);
static PENDING_TOGGLE_PAUSE: AtomicBool = AtomicBool::new(false);
static PENDING_RECREATE_TRAY: AtomicBool = AtomicBool::new(false);
static SHOULD_QUIT: AtomicBool = AtomicBool::new(false);
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static WHEEL_EPOCH: OnceLock<Instant> = OnceLock::new();

fn monotonic_ms() -> u64 {
    WHEEL_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelSource {
    RawInput,
    MouseHook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelAxis {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy)]
struct PendingWheelMatch {
    source: WheelSource,
    axis: WheelAxis,
    remaining: i32,
    t_ms: u64,
}

/// Cross-source paired deduplicator between `WM_INPUT` (`RIM_TYPEMOUSE`) and `WH_MOUSE_LL`.
///
/// - Physical mice fire both `WH_MOUSE_LL` and `WM_INPUT` with matching `(axis, delta)` within a
///   few milliseconds (in either order) -> paired & emitted once.
/// - Third-party smooth-scroll drivers that split raw HID `-120` into multiple smaller hook deltas
///   are absorbed via same-sign residual matching within the dedup window.
/// - Windows Precision Touchpad two-finger scroll fires `WH_MOUSE_LL` only -> every event passes
///   through with zero throttling.
/// - Physical mice over elevated (UIPI) windows fall back to `WM_INPUT` -> every event passes.
struct WheelDeduplicator {
    recent: Vec<PendingWheelMatch>,
}

const WHEEL_DEDUP_WINDOW_MS: u64 = 40;
const WHEEL_DEDUP_CAPACITY: usize = 32;

impl WheelDeduplicator {
    const fn new() -> Self {
        Self { recent: Vec::new() }
    }

    fn clear(&mut self) {
        self.recent.clear();
    }

    fn accept(&mut self, source: WheelSource, axis: WheelAxis, delta: i32, t_ms: u64) -> i32 {
        if delta == 0 {
            return 0;
        }
        self.recent
            .retain(|e| t_ms.saturating_sub(e.t_ms) <= WHEEL_DEDUP_WINDOW_MS);

        // Pass 1: exact opposite-source match (preserves 1:1 pairing for uneven notches)
        if let Some(pos) = self.recent.iter().position(|e| {
            e.source != source
                && e.axis == axis
                && e.remaining == delta
                && t_ms.saturating_sub(e.t_ms) <= WHEEL_DEDUP_WINDOW_MS
        }) {
            self.recent.remove(pos);
            return 0;
        }

        // Pass 2: same-sign residual consumption across opposite sources (smooth-scroll drivers)
        let mut left = delta;
        let sign = delta.signum();
        let mut idx = 0usize;
        while left != 0 && idx < self.recent.len() {
            let e = &mut self.recent[idx];
            if e.source != source
                && e.axis == axis
                && e.remaining.signum() == sign
                && t_ms.saturating_sub(e.t_ms) <= WHEEL_DEDUP_WINDOW_MS
            {
                let consume = left.abs().min(e.remaining.abs()) * sign;
                left -= consume;
                e.remaining -= consume;
                if e.remaining == 0 {
                    self.recent.remove(idx);
                    continue;
                }
            }
            idx += 1;
        }

        if left == 0 {
            return 0;
        }

        if self.recent.len() >= WHEEL_DEDUP_CAPACITY {
            self.recent.remove(0);
        }
        self.recent.push(PendingWheelMatch {
            source,
            axis,
            remaining: left,
            t_ms,
        });
        left
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawMouseEvent {
    LeftDown(i32,i32),
    LeftUp,
    RightDown(i32,i32),
    MiddleDown(i32,i32),
    Wheel(i32),
    HWheel(i32),
}

struct MouseQueueState {
    events: Vec<RawMouseEvent>,
    wheel_dedup: WheelDeduplicator,
}

impl MouseQueueState {
    const fn new() -> Self {
        Self {
            events: Vec::new(),
            wheel_dedup: WheelDeduplicator::new(),
        }
    }

    fn clear(&mut self) {
        self.events.clear();
        self.wheel_dedup.clear();
    }

    fn push_wheel(&mut self, source: WheelSource, axis: WheelAxis, delta: i32, t_ms: u64) {
        let net = self.wheel_dedup.accept(source, axis, delta, t_ms);
        if net == 0 {
            return;
        }
        match axis {
            WheelAxis::Vertical => {
                if let Some(RawMouseEvent::Wheel(prev)) = self.events.last_mut() {
                    *prev = prev.saturating_add(net);
                } else if self.events.len() < 64 {
                    self.events.push(RawMouseEvent::Wheel(net));
                }
            }
            WheelAxis::Horizontal => {
                if let Some(RawMouseEvent::HWheel(prev)) = self.events.last_mut() {
                    *prev = prev.saturating_add(net);
                } else if self.events.len() < 64 {
                    self.events.push(RawMouseEvent::HWheel(net));
                }
            }
        }
    }
}

static MOUSE_QUEUE: Mutex<MouseQueueState> = Mutex::new(MouseQueueState::new());
static PET_QUEUE: Mutex<Vec<pet_mode::PetInput>> = Mutex::new(Vec::new());

struct MouseHookGuard(HHOOK);

impl MouseHookGuard {
    fn install(hinstance: HINSTANCE) -> Option<Self> {
        unsafe {
            SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), hinstance, 0)
                .ok()
                .map(Self)
        }
    }
}

impl Drop for MouseHookGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = UnhookWindowsHookEx(self.0);
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn restore_system_cursors() {
    if CURSOR_REPLACED.swap(false, Ordering::SeqCst) {
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_SENDCHANGE);
        }
    }
}

struct CursorGuard;
impl Drop for CursorGuard {
    fn drop(&mut self) {
        restore_system_cursors();
    }
}

struct TimerPeriodGuard;
impl TimerPeriodGuard {
    fn new() -> Self {
        unsafe {
            let _ = timeBeginPeriod(1);
        }
        Self
    }
}
impl Drop for TimerPeriodGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = timeEndPeriod(1);
        }
    }
}

struct LayeredBuffer {
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
    pixmap: Pixmap,
}

impl LayeredBuffer {
    fn new(width: u32, height: u32) -> Result<Self, String> {
        unsafe {
            let hdc = CreateCompatibleDC(HDC::default());
            if hdc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // top-down 32-bit DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..zeroed()
                },
                ..zeroed()
            };
            let mut bits: *mut std::ffi::c_void = null_mut();
            let hbmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
            let old_obj = SelectObject(hdc, HGDIOBJ(hbmp.0));
            let pixmap = Pixmap::new(width, height).ok_or("Pixmap allocation failed")?;
            Ok(Self {
                hdc,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
                width,
                height,
                pixmap,
            })
        }
    }

    fn blit_pixmap_to_dib(&mut self) {
        let src = self.pixmap.data();
        unsafe {
            let dst = std::slice::from_raw_parts_mut(self.bits, src.len());
            for (s, d) in src
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.as_chunks_mut::<4>().0.iter_mut())
            {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        }
    }
}

impl Drop for LayeredBuffer {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.hdc, self.old_obj);
            let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
            let _ = DeleteDC(self.hdc);
        }
    }
}

/// Watches Windows master volume and distinguishes Volume Up (loud MEOW!) vs Down/Mute (soft MEOW).
/// Tracks endpoint device ID so switching headphones/speakers re-baselines without a spurious MEOW.
struct VolumeWatcher {
    enumerator: Option<IMMDeviceEnumerator>,
    endpoint: Option<IAudioEndpointVolume>,
    device_id: Option<String>,
    last_vol: Option<f32>,
    last_mute: Option<bool>,
    recheck_ticks: u32,
}

impl VolumeWatcher {
    fn new() -> Self {
        let mut w = Self {
            enumerator: None,
            endpoint: None,
            device_id: None,
            last_vol: None,
            last_mute: None,
            recheck_ticks: 0,
        };
        w.acquire_endpoint();
        w
    }

    fn acquire_endpoint(&mut self) {
        unsafe {
            if self.enumerator.is_none() {
                self.enumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
            }
            let Some(en) = self.enumerator.as_ref() else {
                self.endpoint = None;
                return;
            };
            let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                self.endpoint = None;
                return;
            };
            let new_id = dev.GetId().ok().map(|pw| {
                let s = pw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(pw.0 as *const _));
                s
            });
            if new_id.is_some() && new_id == self.device_id && self.endpoint.is_some() {
                return;
            }
            if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                if self.device_id != new_id {
                    self.device_id = new_id;
                    self.last_vol = None;
                    self.last_mute = None;
                }
                self.endpoint = Some(vol);
                return;
            }
            self.endpoint = None;
        }
    }

    fn poll_change(&mut self) -> Option<f32> {
        self.recheck_ticks = self.recheck_ticks.wrapping_add(1);
        if self.endpoint.is_none() || self.recheck_ticks % 25 == 0 {
            self.acquire_endpoint();
        }
        let ep = self.endpoint.as_ref()?;
        unsafe {
            let Ok(v) = ep.GetMasterVolumeLevelScalar() else {
                self.endpoint = None;
                return None;
            };
            let m = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let res = match (self.last_vol, self.last_mute) {
                (Some(pv), Some(pm)) => {
                    if m != pm {
                        Some(if m { 0.0 } else { 1.0 })
                    } else if (v - pv).abs() > 0.006 {
                        Some(if v > pv { 1.0 } else { 0.0 })
                    } else {
                        None
                    }
                }
                _ => None,
            };
            self.last_vol = Some(v);
            self.last_mute = Some(m);
            res
        }
    }
}

#[path="chase.rs"]
mod chase;
#[path="pet_mode.rs"]
mod pet_mode;
struct WinApp {
    duty:Duty,
    chase:chase::Chase,
    pet: pet_mode::PetRuntime,
    pet_areas: Vec<crate::contracts::Area>,
    pet_screen_anchor: (f32, f32),
    hit_active: bool,
    win_origin: (i32, i32),
    last_draw:f64,
    render_due:f64,
    pointer_dpi:f32,
    pointer_pos:(f32,f32),
    last_move:f64,
    hwnd: HWND,
    away_hwnd: HWND,
    config: AppConfig,
    controller: CatController,
    renderer: CatRenderer,
    audio: AudioEngine,
    ripples: Vec<ClickRipple>,
    buffer: LayeredBuffer,
    away_buffer: LayeredBuffer,
    tray_icon: HICON,
    dot_position: (i32,i32), dot_cache: Option<(u32,u8,u32)>,
    hidden_cursor_template: Option<HICON>,
    volume: VolumeWatcher,
    start_instant: Instant,
    sleep_since_ms: f64,
    frame_counter: u64,
    dpi_scale: f32,
    system_busy: bool,
    paused: bool,
    hidden_by_fullscreen: bool,
    visible: bool,
    away_visible: bool,
    show_bones: bool,
    last_mode_applied: CursorMode,
    left_down: bool,
    drag_origin: (f32, f32),
    dragging: bool,
    away_dot_alpha: f32,
    tray_retries_left: u8,
    next_tray_retry: Option<Instant>,
}

impl WinApp {
    fn new(hwnd: HWND, away_hwnd: HWND, config: AppConfig) -> Result<Self, String> {
        let (sx, sy) = query_cursor_pos();
        let dpi_scale = query_dpi_scale_at(sx as i32, sy as i32);
        let total_scale = (config.active_scale() * dpi_scale * BASE_RENDER_SCALE).clamp(0.55, 4.5);
        let px_w = (CANVAS_W * total_scale).ceil().max(96.0) as u32 + 2;
        let px_h = (CANVAS_H * total_scale).ceil().max(96.0) as u32 + 2;
        let away_dim = away_buffer_dim(dpi_scale);

        let buffer = LayeredBuffer::new(px_w, px_h)?;
        let away_buffer = LayeredBuffer::new(away_dim, away_dim)?;
        let tray_icon = create_hicon_from_pixmap(&render_tray_icon(32), true, 0, 0)?;

        let hidden_cursor_template = create_hidden_cursor().ok();

        let mut controller = CatController::new(sx, sy, total_scale);
        controller.set_dpi_scale(dpi_scale);
        let (vx, vy, vw, vh) = query_virtual_desktop_bounds();
        controller.set_bounds_rect(vx, vy, vx + vw, vy + vh);

        let audio = AudioEngine::new(config.sound_enabled);

        let pet_seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64
            | 1;
        let pet_areas = duty::work_areas(config.pet_screens, (sx, sy));

        let mut app = Self {
            duty:Duty::load(),
            chase:chase::Chase::new((sx,sy)),
            pet: pet_mode::PetRuntime::new(Point { x: sx, y: sy }, pet_seed),
            pet_areas,
            pet_screen_anchor: (sx, sy),
            hit_active: false,
            win_origin: (0, 0),
            last_draw:-1e6,render_due:0.,pointer_dpi:dpi_scale,pointer_pos:(sx,sy),last_move:0.,
            hwnd,
            away_hwnd,
            config,
            controller,
            renderer: CatRenderer::new(),
            audio,
            ripples: Vec::with_capacity(8),
            buffer,
            away_buffer,
            tray_icon,
            dot_position:(0,0), dot_cache: None,
            hidden_cursor_template,
            volume: VolumeWatcher::new(),
            start_instant: Instant::now(),
            sleep_since_ms: -1e9,
            frame_counter: 0,
            dpi_scale,
            system_busy: false,
            paused: false,
            hidden_by_fullscreen: false,
            visible: true,
            away_visible: false,
            show_bones: false,
            last_mode_applied: CursorMode::Follow,
            left_down: false,
            drag_origin: (sx, sy),
            dragging: false,
            away_dot_alpha: 0.0,
            tray_retries_left: 0,
            next_tray_retry: None,
        };

        #[cfg(test)]
        if hwnd.is_invalid() {
            app.sync_audio_mix();
            return Ok(app);
        }
        app.sync_audio_mix();
        app.ensure_tray_icon();
        app.set_capture();
        app.bind_rest_hotkey(app.duty.rest_key, app.duty.rest_hotkey_on);
        if app.duty.off{app.begin_trip(true);}
        app.sync_cursor_replacement();
        Ok(app)
    }

    fn total_scale(&self) -> f32 {
        (self.config.active_scale() * self.dpi_scale * BASE_RENDER_SCALE).clamp(0.55, 4.5)
    }

    fn now_ms(&self) -> f64 {
        self.start_instant.elapsed().as_secs_f64() * 1000.0
    }

    fn ensure_buffer_size(&mut self) {
        let s = self.total_scale();
        self.controller.set_scale(s);
        self.controller.set_dpi_scale(self.dpi_scale);
        let want_w = (CANVAS_W * s).ceil().max(96.0) as u32 + 2;
        let want_h = (CANVAS_H * s).ceil().max(96.0) as u32 + 2;
        if self.buffer.width != want_w || self.buffer.height != want_h {
            if let Ok(new_buf) = LayeredBuffer::new(want_w, want_h) {
                self.buffer = new_buf;
            }
        }
        let want_away = away_buffer_dim(self.dpi_scale);
        if self.away_buffer.width != want_away {
            if let Ok(new_away) = LayeredBuffer::new(want_away, want_away) {
                self.away_buffer = new_away; self.dot_cache=None;
            }
        }
    }

    fn add_tray_icon(&self) -> bool {
        let nid = make_tray_nid(self.hwnd, self.tray_icon);
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                return true;
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
        }
    }

    fn ensure_tray_icon(&mut self) {
        if self.add_tray_icon() {
            self.tray_retries_left = 0;
            self.next_tray_retry = None;
        } else {
            self.tray_retries_left = 10;
            self.next_tray_retry = Some(Instant::now() + Duration::from_millis(500));
        }
    }

    fn poll_tray_retry(&mut self) {
        let Some(due) = self.next_tray_retry else {
            return;
        };
        if Instant::now() < due {
            return;
        }
        if self.add_tray_icon() || self.tray_retries_left <= 1 {
            self.tray_retries_left = 0;
            self.next_tray_retry = None;
        } else {
            self.tray_retries_left -= 1;
            self.next_tray_retry = Some(Instant::now() + Duration::from_millis(500));
        }
    }

    fn remove_tray_icon(&self) {
        let nid = make_tray_nid(self.hwnd, self.tray_icon);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn sync_cursor_replacement(&mut self) {
        let active = !self.paused
            && !self.hidden_by_fullscreen
            && !self.duty.active()
            && self.config.work_mode == WorkMode::Follow;
        let desired_mode = if active {
            self.config.cursor_mode
        } else {
            CursorMode::Follow
        };

        if desired_mode == CursorMode::Follow {
            restore_system_cursors();
            self.last_mode_applied = CursorMode::Follow;
            return;
        }

        if !CURSOR_REPLACED.load(Ordering::SeqCst) || self.last_mode_applied != desired_mode {
            let template = match desired_mode {
                CursorMode::ReplaceDot => self.hidden_cursor_template,
                CursorMode::HideCursor => self.hidden_cursor_template,
                CursorMode::Follow => None,
            };
            if let Some(tpl) = template {
                unsafe {
                    if let Ok(c1) = CopyIcon(tpl) {
                        let _ = SetSystemCursor(HCURSOR(c1.0), OCR_NORMAL);
                    }
                    if let Ok(c2) = CopyIcon(tpl) {
                        let _ = SetSystemCursor(HCURSOR(c2.0), OCR_HAND);
                    }
                    CURSOR_REPLACED.store(true, Ordering::SeqCst);
                    self.last_mode_applied = desired_mode;
                }
            }
        }
    }

    fn set_away_visibility(&mut self, show: bool) {
        if self.away_visible == show {
            return;
        }
        self.away_visible = show;
        unsafe {
            let _ = ShowWindow(
                self.away_hwnd,
                if show { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
    }

    fn set_visibility(&mut self, show: bool) {
        if self.visible == show {
            return;
        }
        self.visible = show;
        unsafe {
            let _ = ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if !show {
            self.cancel_pet_interaction();
            if self.config.lazy {self.chase.reset(self.controller.aim());self.controller.reset_gestures();}
            self.set_away_visibility(false);
            self.away_dot_alpha = 0.0;
            self.left_down = false;
            if self.dragging {
                self.dragging = false;
                self.controller.drop_grab();
            }
            self.audio.stop_sfx(SfxId::Fall);
            self.audio.set_loop(LoopId::Purr, false, 1.0, 0.1, 0.1);
            self.audio.set_loop(LoopId::Roll, false, 1.0, 0.1, 0.1);
            self.audio.set_loop(LoopId::Sleep, false, 1.0, 0.1, 0.1);
        }
        self.sync_cursor_replacement();
    }

    fn cancel_drag(&mut self){
        self.left_down=false;
        if self.dragging{self.controller.drop_grab();self.dragging=false;}
    }

    fn set_interactive_window(&mut self, interactive: bool) {
        if self.hit_active == interactive || self.hwnd.is_invalid() {
            return;
        }
        self.hit_active = interactive;
        unsafe {
            let cur = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            let next = if interactive {
                cur & !WS_EX_TRANSPARENT.0
            } else {
                cur | WS_EX_TRANSPARENT.0
            };
            if next != cur {
                let _ = SetWindowLongW(self.hwnd, GWL_EXSTYLE, next as i32);
            }
        }
    }

    fn pet_world_from<'a>(
        areas: &'a [crate::contracts::Area],
        now_ms: f64,
        dt: f32,
        scale: f32,
        cur: (f32, f32),
        pointer: (f32, f32),
        rest: (f32, f32),
    ) -> World<'a> {
        World {
            now: now_ms / 1000.0,
            dt,
            scale,
            center: Point { x: cur.0, y: cur.1 },
            pointer: Point { x: pointer.0, y: pointer.1 },
            areas,
            footprint: Point {
                x: 42.0 * scale,
                y: 38.0 * scale,
            },
            rest: Point { x: rest.0, y: rest.1 },
        }
    }

    pub(super) fn sync_audio_mix(&self) {
        self.audio.set_enabled(self.config.sound_enabled && !self.duty.off);
        self.audio.set_volume(self.config.volume);
        for idx in 0..4 {
            let (vol, muted) = self.config.category_audio(idx);
            self.audio.set_category(AudioCategory::from_index(idx), vol, muted);
        }
    }

    pub(super) fn refresh_pet_areas(&mut self) {
        self.pet_areas = duty::work_areas(self.config.pet_screens, self.pet_screen_anchor);
    }

    pub(super) fn move_pet_to_cursor_screen(&mut self) {
        let ptr = query_cursor_pos();
        self.pet_screen_anchor = ptr;
        self.refresh_pet_areas();
        let target = if let Some(a) = self.pet_areas.first() {
            let lo_x = a.min.x + 60.0;
            let hi_x = (a.max.x - 60.0).max(lo_x);
            let lo_y = a.min.y + 60.0;
            let hi_y = (a.max.y - 60.0).max(lo_y);
            Point {
                x: ptr.0.clamp(lo_x, hi_x),
                y: ptr.1.clamp(lo_y, hi_y),
            }
        } else {
            Point { x: ptr.0, y: ptr.1 }
        };
        let now_ms = self.now_ms();
        self.pet.sync_position(target);
        self.controller.sync_cursor_silent(target.x, target.y, now_ms);
        self.render_due = 0.;
    }

    pub(super) fn cancel_pet_interaction(&mut self) {
        let ptr = query_cursor_pos();
        let w = Self::pet_world_from(
            &self.pet_areas,
            self.now_ms(),
            0.0,
            self.total_scale(),
            self.controller.root_screen(),
            ptr,
            self.duty.destination,
        );
        self.pet.cancel(w, &self.config);
        self.set_interactive_window(false);
        if let Ok(mut q) = PET_QUEUE.lock() {
            q.clear();
        }
    }

    pub(super) fn toggle_work_mode(&mut self) {
        self.cancel_drag();
        self.cancel_pet_interaction();
        self.config.work_mode = match self.config.work_mode {
            WorkMode::Follow => WorkMode::Pet,
            WorkMode::Pet => WorkMode::Follow,
        };
        let cur = self.controller.root_screen();
        self.pet_screen_anchor = cur;
        self.pet.sync_position(Point { x: cur.0, y: cur.1 });
        self.refresh_pet_areas();
        self.controller.reset_gestures();
        self.controller.rest_schedule = if self.config.work_mode == WorkMode::Pet {
            Some([1.0e9, 1.0e9, 1.0e9])
        } else {
            None
        };
        self.chase.reset(self.controller.aim());
        self.set_away_visibility(false);
        self.ensure_buffer_size();
        self.sync_cursor_replacement();
        self.config.save();
        self.render_due = 0.;
        panel::redraw();
    }

    fn process_queued_mouse_events(&mut self) {
        if self.config.work_mode == WorkMode::Pet {
            // Desktop pet ignores unrelated global clicks and handles direct window input only.
            if let Ok(mut q) = MOUSE_QUEUE.lock() {
                q.clear();
            }
            let pet_events: Vec<pet_mode::PetInput> = if let Ok(mut q) = PET_QUEUE.lock() {
                if q.is_empty() {
                    return;
                }
                std::mem::take(&mut *q)
            } else {
                return;
            };
            if self.duty.active() || self.paused || self.hidden_by_fullscreen {
                self.cancel_pet_interaction();
                return;
            }
            let now_ms = self.now_ms();
            let scale = self.total_scale();
            let ptr = query_cursor_pos();
            self.render_due = 0.;
            for ev in pet_events {
                let cur = self.controller.root_screen();
                let w = Self::pet_world_from(
                    &self.pet_areas,
                    now_ms,
                    0.0,
                    scale,
                    cur,
                    ptr,
                    self.duty.destination,
                );
                self.pet
                    .handle_input(ev, w, &self.config, &mut self.controller, now_ms);
            }
            return;
        }
        if let Ok(mut q) = PET_QUEUE.lock() {
            q.clear();
        }
        let events: Vec<RawMouseEvent> = if let Ok(mut q) = MOUSE_QUEUE.lock() {
            if q.events.is_empty() {
                return;
            }
            std::mem::take(&mut q.events)
        } else {
            return;
        };

        if self.duty.active()||self.paused || self.hidden_by_fullscreen {
            return;
        }
        let (cx, cy) = query_cursor_pos();
        let now_ms = self.now_ms();
        if panel::parking(cx,cy,self.total_scale()).is_some(){
            self.cancel_drag();return;
        }
        let scale=self.total_scale();
        self.render_due=0.;
        for ev in events {
            match ev {
                RawMouseEvent::LeftDown(x,y) => {
                    let (cx,cy)=if self.config.lazy{(x as f32,y as f32)}else{(cx,cy)};
                    self.left_down = true;
                    self.drag_origin = (cx, cy);
                    self.dragging = false;
                    if self.config.lazy{
                        self.chase.click(&mut self.controller,PawSide::Left,(cx,cy),scale,now_ms);
                    }else{self.controller.press(PawSide::Left, Some(cx), Some(cy), Some(now_ms));}
                }
                RawMouseEvent::LeftUp => {
                    self.left_down = false;
                    if self.dragging {
                        self.dragging = false;
                        self.controller.drop_grab();
                    }
                }
                RawMouseEvent::RightDown(x,y) => {
                    let (cx,cy)=if self.config.lazy{(x as f32,y as f32)}else{(cx,cy)};
                    if self.config.lazy{
                        self.chase.click(&mut self.controller,PawSide::Right,(cx,cy),scale,now_ms);
                    }else{self.controller.press(PawSide::Right, Some(cx), Some(cy), Some(now_ms));}
                }
                RawMouseEvent::MiddleDown(x,y) => {
                    let (cx,cy)=if self.config.lazy{(x as f32,y as f32)}else{(cx,cy)};
                    if self.config.lazy{
                        self.chase.click(&mut self.controller,PawSide::Both,(cx,cy),scale,now_ms);
                    }else{self.controller.press(PawSide::Both, Some(cx), Some(cy), Some(now_ms));}
                }
                RawMouseEvent::Wheel(d) => {
                    // Windows wheel down is negative (`-120`); invert so wheel down rolls forward (+1)
                    self.controller.scroll(0.0, -(d as f32), Some(now_ms));
                }
                RawMouseEvent::HWheel(d) => {
                    self.controller.scroll(d as f32, 0.0, Some(now_ms));
                }
            }
        }
    }

    fn update_dot(&mut self,cx:f32,cy:f32){
        let pt_src=POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };


        if !self.duty.active() && self.config.cursor_mode == CursorMode::ReplaceDot {
            if !pointer_is_arrow() {
                self.set_away_visibility(false);
                return;
            }
            // The dot is a separate click-through surface below the cat.
            let d=(8.0*self.config.scale*self.config.dot_scale*self.pointer_dpi).round().max(3.) as u32;
            let required=(d*4/3+6)&!1;
            if self.away_buffer.width<required {
                if let Ok(new)=LayeredBuffer::new(required,required){self.away_buffer=new; self.dot_cache=None;}
            }
            let key=(d,self.config.dot_style,self.away_buffer.width);
            let changed=self.dot_cache!=Some(key);
            if changed {
                paint_dot(&mut self.away_buffer.pixmap,d,self.config.dot_style);
                self.away_buffer.blit_pixmap_to_dib();
                self.dot_cache=Some(key);
            }
            let h=self.away_buffer.width as i32/2;
            let pos=POINT{x:cx.round() as i32-h,y:cy.round() as i32-h};
            let first=!self.away_visible;
            if !first && !changed && self.dot_position==(pos.x,pos.y) && self.frame_counter%120!=0 {return;}
            self.dot_position=(pos.x,pos.y);
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER;
                if first || changed {
                    let dim=SIZE{cx:h*2,cy:h*2};
                    let _=UpdateLayeredWindow(self.away_hwnd,HDC::default(),Some(&pos),Some(&dim),
                        self.away_buffer.hdc,Some(&pt_src),COLORREF(0),Some(&blend),ULW_ALPHA);
                }
                self.set_away_visibility(true);
                let flags=if first || self.frame_counter%120==0 {SWP_NOACTIVATE|SWP_NOSIZE}
                    else {SWP_NOACTIVATE|SWP_NOSIZE|SWP_NOZORDER};
                let _=SetWindowPos(self.away_hwnd,self.hwnd,pos.x,pos.y,0,0,flags);
            }
            return;
        }

    }
    fn on_tick(&mut self, dt: f32) {
        self.frame_counter = self.frame_counter.wrapping_add(1);

        if self.frame_counter % (if self.duty.active(){8}else{45}) == 0 {
            let fs = self.config.pause_in_fullscreen && is_fullscreen_app_active();
            if fs != self.hidden_by_fullscreen {
                self.hidden_by_fullscreen = fs;
            }
        }

        let should_show = !self.paused && !self.hidden_by_fullscreen;
        self.set_visibility(should_show);
        if !should_show {
            return;
        }

        let (cx, cy) = query_cursor_pos();
        let now_ms = self.now_ms();

        if (cx,cy)!=self.pointer_pos{
            self.last_move=now_ms;self.pointer_pos=(cx,cy);
            self.pointer_dpi=query_dpi_scale_at(cx as i32,cy as i32);
        }
        if self.frame_counter % 8 == 0 {
            let (ax,ay)=if self.config.lazy||self.duty.active(){self.controller.root_screen()}else{(cx,cy)};
            let new_dpi = query_dpi_scale_at(ax as i32, ay as i32);
            if (new_dpi - self.dpi_scale).abs() > 0.01 {
                self.dpi_scale = new_dpi;
                self.ensure_buffer_size();
            }
        }
        if self.frame_counter % (if self.duty.off{40}else{180}) == 0 {
            self.chase.refresh();
            if self.config.work_mode == WorkMode::Pet {
                self.refresh_pet_areas();
            }
            if self.duty.off && self.duty.phase==Phase::Sleep {self.check_destination();}
            let (vx, vy, vw, vh) = query_virtual_desktop_bounds();
            self.controller.set_bounds_rect(vx, vy, vx + vw, vy + vh);
        }

        let is_pet_active = self.config.work_mode == WorkMode::Pet && !self.duty.active();
        let pet_out = if is_pet_active {
            self.set_away_visibility(false);
            if self.frame_counter % 9 == 0 && self.config.system_volume_meow {
                if let Some(loud) = self.volume.poll_change() {
                    self.controller.meow(loud);
                }
            }
            let alt_down = unsafe { (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 };
            let hit_body = pet_mode::hit_test_pixmap(&self.buffer.pixmap, self.win_origin, (cx, cy), self.total_scale());
            let want_interactive = !self.config.pet_click_through && hit_body && !alt_down;
            self.set_interactive_window(want_interactive);

            let scale = self.total_scale();
            let cur = self.controller.root_screen();
            let w = Self::pet_world_from(
                &self.pet_areas,
                now_ms,
                dt,
                scale,
                cur,
                (cx, cy),
                self.duty.destination,
            );
            let res = self.pet.step(w, &self.config, &mut self.controller, hit_body, dt, now_ms);
            if let Some(loud) = res.meow_loud {
                let voice_rate = self.config.coat.palette().voice_rate;
                self.audio.play_meow(loud, voice_rate);
            }
            if let Some(both) = res.pat_both {
                self.audio.play_pat(both);
            }
            Some(res)
        } else {
            self.set_interactive_window(false);
            if self.duty.active(){
                self.controller.lazy_input=self.config.lazy;
                self.system_busy=false;self.advance_duty(dt,now_ms,(cx,cy));
            }else{
            if self.frame_counter % 8 == 0 {
                let busy = is_system_cursor_busy();
                if busy != self.system_busy {
                    self.system_busy = busy;
                    self.controller.set_loading(busy);
                }
            }

            if self.frame_counter % 9 == 0 && self.config.system_volume_meow {
                if let Some(loud) = self.volume.poll_change() {
                    self.controller.meow(loud);
                }
            }

            // Guard against missed WM_INPUT LeftUp across UAC / elevated windows
            if self.left_down && self.frame_counter % 10 == 0 {
                let still_down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                if !still_down {
                    self.left_down = false;
                    if self.dragging {
                        self.dragging = false;
                        self.controller.drop_grab();
                    }
                }
            }

            // Track pointer movement & Windows desktop drag -> stretch pose
            let scale=self.total_scale();
            let park=panel::parking(cx,cy,scale);
            if park.is_some(){self.cancel_drag();}
            let held=self.left_down && (self.dragging||(cx-self.drag_origin.0).hypot(cy-self.drag_origin.1)>10.*self.dpi_scale);
            if self.config.lazy && held{
                let contact=self.chase.contact(&mut self.controller,(cx,cy),scale,now_ms,self.dragging);
                if self.dragging&&!contact{self.controller.drop_grab();}
                self.dragging=contact;
                if !contact{self.chase.tick(&self.config,&mut self.controller,(cx,cy),scale,dt,now_ms,true,park);}
            }else{
                self.chase.tick(&self.config,&mut self.controller,(cx,cy),scale,dt,now_ms,false,park);
                if !self.config.lazy && held && !self.dragging && self.controller.grab(2.0,0.,f64::INFINITY){self.dragging=true;}
            }
            }
            None
        };

        let (draw_x, draw_y, draw_pose, draw_state, out_hotspot, out_away) = if let Some(p) = pet_out {
            (p.x, p.y, p.pose, p.state, (p.x, p.y), 0.0)
        } else {
            let out = self.controller.update(dt, Some(now_ms));
            (out.x, out.y, out.pose, out.state, out.hotspot, out.away)
        };
        let total_scale = self.total_scale();
        let voice_rate = self.config.coat.palette().voice_rate;

        // Dispatch controller events -> polyphonic audio + click ripples
        for ev in self.controller.take_events() {
            match ev {
                ControllerEvent::Hit { side, x, y } => {
                    if self.config.lazy && self.chase.quiet_paw {continue;}
                    self.audio.play_pat(side == PawSide::Both);
                    if self.config.click_ripple {
                        if self.ripples.len() >= 8 {
                            self.ripples.remove(0);
                        }
                        self.ripples.push(ClickRipple {
                            x,
                            y,
                            age: 0.0,
                            scale: if side == PawSide::Both {
                                total_scale * 1.4
                            } else {
                                total_scale
                            },
                        });
                    }
                }
                ControllerEvent::Meow { loud } => {
                    self.audio.play_meow(loud, voice_rate);
                }
                ControllerEvent::StateChanged { state, prev } => {
                    if state == ClipId::Stretch {
                        self.audio.play_one_shot(SfxId::Rub, 1.0, 0.1);
                    } else if prev == ClipId::Stretch && state != ClipId::SpinFall {
                        self.audio.play_one_shot(SfxId::Drop, 1.0, 0.1);
                    }
                    if state == ClipId::SpinFall {
                        self.audio.play_one_shot(SfxId::Fall, 1.0, 0.0);
                    } else if prev == ClipId::SpinFall {
                        self.audio.stop_sfx(SfxId::Fall);
                    }
                    if state == ClipId::Sleep {
                        self.sleep_since_ms = now_ms;
                    }
                }
            }
        }

        // Update looping ambient sounds (`mV.frame` parity)
        let want_purr = pet_out.map(|p| p.purring).unwrap_or(draw_state == ClipId::Purr360);
        self.audio.set_loop(
            LoopId::Purr,
            want_purr,
            voice_rate,
            0.35,
            0.6,
        );
        self.audio
            .set_loop(LoopId::Roll, draw_state == ClipId::Roll, 1.0, 0.08, 0.12);
        self.audio.set_loop(
            LoopId::Sleep,
            draw_state == ClipId::Sleep && (now_ms - self.sleep_since_ms) < 14_000.0,
            voice_rate,
            1.2,
            1.6,
        );

        // Advance ripples
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < 0.5);

        if !is_pet_active {
            self.update_dot(cx,cy);
        }
        if self.duty.phase==Phase::Sleep && !self.duty.animate && self.render_due>0. {return;}
        let hz=if self.duty.phase==Phase::Sleep{10.}else if is_pet_active {
            match draw_state {
                ClipId::Sleep if self.controller.sleep_settled() => 10.,
                ClipId::Sit | ClipId::Idle => 24.,
                ClipId::Walk => 60.,
                _ => 0.,
            }
        } else if !self.duty.active() && self.config.lazy && self.config.economy && self.ripples.is_empty() && self.controller.flourish==0. {
            match draw_state {ClipId::Sleep if self.controller.sleep_settled()=>12.,ClipId::Sit=>20.,ClipId::Idle=>30.,ClipId::Walk=>60.,_=>0.}
        }else{0.};
        if hz>0. && now_ms+1.<self.render_due && self.last_draw+1000./hz>now_ms+1. {return;}
        self.last_draw=now_ms;
        self.render_due=if hz>0.{let interval=1000./hz;self.render_due.clamp(now_ms-interval*0.5,now_ms)+interval}else{0.};
        // True subpixel positioning: floor window coordinate + fractional pixel offset inside canvas
        let exact_x = draw_x - ANCHOR_X * total_scale;
        let exact_y = draw_y - ANCHOR_Y * total_scale;
        let win_x = exact_x.floor() as i32;
        let win_y = exact_y.floor() as i32;
        self.win_origin = (win_x, win_y);
        let sub_x = (exact_x - win_x as f32).clamp(0.0, 1.0);
        let sub_y = (exact_y - win_y as f32).clamp(0.0, 1.0);

        self.buffer.pixmap.fill(Color::TRANSPARENT);
        if self.config.click_ripple && !self.ripples.is_empty() {
            draw_click_ripples(
                &mut self.buffer.pixmap,
                &self.ripples,
                (draw_x, draw_y),
                total_scale,
                self.dpi_scale,
                (sub_x, sub_y),
            );
        }

        // Clamp MEOW speech bubble to intersection of overlay buffer & current monitor viewport
        let (ml, mt, mr, mb) = query_monitor_rect_at(draw_x as i32, draw_y as i32);
        let buf_w = self.buffer.width as f32;
        let buf_h = self.buffer.height as f32;
        let vx0 = (ml - win_x as f32).clamp(0.0, buf_w);
        let vy0 = (mt - win_y as f32).clamp(0.0, buf_h);
        let vx1 = (mr - win_x as f32).clamp(0.0, buf_w);
        let vy1 = (mb - win_y as f32).clamp(0.0, buf_h);
        let view_rect = if vx1 - vx0 > 24.0 && vy1 - vy0 > 24.0 {
            [vx0, vy0, vx1, vy1]
        } else {
            [0.0, 0.0, buf_w, buf_h]
        };

        self.renderer.draw(
            &mut self.buffer.pixmap,
            &draw_pose,
            DrawOpts {
                x: ANCHOR_X * total_scale + sub_x,
                y: ANCHOR_Y * total_scale + sub_y,
                scale: total_scale,
                coat: self.config.coat,
                shadow: true,
                outline: true,
                rim: true,
                fx: true,
                debug: self.show_bones,
                view: Some(view_rect),
            },
            Transform::identity(),
        );
        self.buffer.blit_pixmap_to_dib();

        let pt_dst = POINT { x: win_x, y: win_y };
        let pt_src = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: self.buffer.width as i32,
            cy: self.buffer.height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                HDC::default(),
                Some(&pt_dst),
                Some(&size),
                self.buffer.hdc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            if self.frame_counter % 120 == 0 {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }

        if is_pet_active || self.duty.active()||self.config.cursor_mode==CursorMode::ReplaceDot{return;}
        self.dot_cache=None;
        // Dedicated cursor-anchored away-dot layered HWND (never clipped in HideCursor mode)
        if self.config.cursor_mode == CursorMode::HideCursor {
            let thresh = (if matches!(draw_state, ClipId::SpinFall | ClipId::Purr360) {
                16.0
            } else {
                70.0
            }) * self.dpi_scale;
            let (hx,hy)=if self.config.lazy{(cx,cy)}else{out_hotspot};
            let show_dot = if self.config.lazy{(draw_x-cx).hypot(draw_y-cy)>thresh}else{out_away>thresh};
            let tau = if show_dot { 0.1 } else { 0.06 };
            self.away_dot_alpha += ((if show_dot { 1.0 } else { 0.0 }) - self.away_dot_alpha)
                * (1.0 - (-dt / tau).exp());
            if self.away_dot_alpha < 0.02 {
                self.away_dot_alpha = 0.0;
                self.set_away_visibility(false);
            } else {
                self.away_buffer.pixmap.fill(Color::TRANSPARENT);
                let half = self.away_buffer.width as f32 * 0.5;
                let ax_exact = hx - half;
                let ay_exact = hy - half;
                let aw_x = ax_exact.floor() as i32;
                let aw_y = ay_exact.floor() as i32;
                let a_sub_x = (ax_exact - aw_x as f32).clamp(0.0, 1.0);
                let a_sub_y = (ay_exact - aw_y as f32).clamp(0.0, 1.0);
                draw_away_dot_centered(
                    &mut self.away_buffer.pixmap,
                    self.dpi_scale,
                    a_sub_x,
                    a_sub_y,
                    self.away_dot_alpha,
                );
                self.away_buffer.blit_pixmap_to_dib();
                self.set_away_visibility(true);
                let apt_dst = POINT { x: aw_x, y: aw_y };
                let asize = SIZE {
                    cx: self.away_buffer.width as i32,
                    cy: self.away_buffer.height as i32,
                };
                unsafe {
                    let _ = UpdateLayeredWindow(
                        self.away_hwnd,
                        HDC::default(),
                        Some(&apt_dst),
                        Some(&asize),
                        self.away_buffer.hdc,
                        Some(&pt_src),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );
                    if self.frame_counter % 120 == 0 {
                        let _ = SetWindowPos(
                            self.away_hwnd,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        } else if self.away_dot_alpha > 0.0 || self.away_visible {
            self.away_dot_alpha = 0.0;
            self.set_away_visibility(false);
        }
    }

    fn handle_menu_command(&mut self, cmd: u32) {
        match cmd {
            CMD_COAT_BLACK => {
                self.config.coat = CoatKind::Black;
                self.config.save();
            }
            CMD_COAT_ORANGE => {
                self.config.coat = CoatKind::Orange;
                self.config.save();
            }
            CMD_SCALE_075 => self.set_scale(0.75),
            CMD_SCALE_100 => self.set_scale(1.0),
            CMD_SCALE_135 => self.set_scale(1.35),
            CMD_SCALE_175 => self.set_scale(1.75),
            CMD_MODE_DOT => {
                self.config.cursor_mode = CursorMode::ReplaceDot;
                self.config.save();
            }
            CMD_MODE_HIDE => {
                self.config.cursor_mode = CursorMode::HideCursor;
                self.config.save();
            }
            CMD_MODE_FOLLOW => {
                self.config.cursor_mode = CursorMode::Follow;
                self.config.save();
            }
            CMD_TOGGLE_RIPPLE => {
                self.config.click_ripple = !self.config.click_ripple;
                self.config.save();
            }
            CMD_TOGGLE_SOUND => {
                self.config.sound_enabled = !self.config.sound_enabled;
                self.audio.set_enabled(self.config.sound_enabled&&!self.duty.off);
                self.config.save();
            }
            CMD_TOGGLE_FULLSCREEN => {
                self.config.pause_in_fullscreen = !self.config.pause_in_fullscreen;
                self.config.save();
            }
            CMD_TOGGLE_BONES => {
                self.show_bones = !self.show_bones;
            }
            CMD_TOGGLE_AUTOSTART => {
                set_autostart(!is_autostart_enabled());
            }
            CMD_ACT_WALK..=CMD_ACT_WAKE=>self.demo(cmd),
            CMD_TOGGLE_PAUSE => {
                self.paused = !self.paused;panel::redraw();
                self.set_visibility(!self.paused && !self.hidden_by_fullscreen);
            }
            CMD_QUIT => {
                SHOULD_QUIT.store(true, Ordering::SeqCst);
            }
            _ => {}
        }
    }

    fn set_scale(&mut self, scale: f32) {
        *self.config.active_scale_mut() = scale;
        self.config.save();
        self.ensure_buffer_size();
    }
}

impl Drop for WinApp {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            restore_system_cursors();
            self.remove_tray_icon();
        }
        unsafe {
            if IsWindow(self.away_hwnd).as_bool() {
                let _ = DestroyWindow(self.away_hwnd);
            }
            let _ = DestroyIcon(self.tray_icon);
            if let Some(hid) = self.hidden_cursor_template {
                let _ = DestroyIcon(hid);
            }
        }
    }
}

pub fn run(config: AppConfig) -> Result<(), String> {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_system_cursors();
        prev_hook(info);
    }));
    let _timer_guard = TimerPeriodGuard::new();

    unsafe {
        let mutex_name = to_wide("Local\\CatCursorDesktopPetSingleton");
        let _mutex = CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr()));
        if windows::Win32::Foundation::GetLastError()
            == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
        {
            return Ok(());
        }

        let _cursor_guard = CursorGuard;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let hinstance: HINSTANCE = GetModuleHandleW(None)
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?
            .into();

        let taskbar_msg = RegisterWindowMessageW(PCWSTR(to_wide("TaskbarCreated").as_ptr()));
        WM_TASKBAR_CREATED.store(taskbar_msg, Ordering::SeqCst);

        let class_name = to_wide("CatCursorOverlayClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..zeroed()
        };
        RegisterClassW(&wc);

        let away_class_name = to_wide("CatCursorAwayDotClass");
        let wc_away = WNDCLASSW {
            lpfnWndProc: Some(away_wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(away_class_name.as_ptr()),
            ..zeroed()
        };
        RegisterClassW(&wc_away);

        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        let hwnd = CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(to_wide("PawStep").as_ptr()),
            WS_POPUP,
            0,
            0,
            280,
            286,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        if taskbar_msg != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, taskbar_msg, MSGFLT_ALLOW, None);
        }
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_TRAYICON, MSGFLT_ALLOW, None);

        let away_hwnd = CreateWindowExW(
            ex_style,
            PCWSTR(away_class_name.as_ptr()),
            PCWSTR(to_wide("PawStep Dot").as_ptr()),
            WS_POPUP,
            0,
            0,
            24,
            24,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW(away) failed: {e}"))?;

        let mut app = WinApp::new(hwnd, away_hwnd, config)?;

        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        let _ = RegisterRawInputDevices(&[rid], size_of::<RAWINPUTDEVICE>() as u32);


        let _mouse_hook = MouseHookGuard::install(hinstance);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let target_fps = query_display_refresh_hz().clamp(60, 120);
        let active_frame_dur = Duration::from_secs_f64(1.0 / target_fps as f64);
        let sleep_frame_dur = Duration::from_secs_f64(1.0 / 30.0);

        let mut last_tick = Instant::now();
        let mut next_frame = Instant::now();
        let mut msg = MSG::default();

        'main_loop: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    SHOULD_QUIT.store(true, Ordering::SeqCst);
                    break 'main_loop;
                }
                if panel::message(&msg,&mut app) {
                    if matches!(msg.message,0x201|0x202|0x20a|0x203){app.cancel_drag();if let Ok(mut q)=MOUSE_QUEUE.lock(){q.clear();}}
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if SHOULD_QUIT.load(Ordering::SeqCst) {
                break;
            }

            if PENDING_RECREATE_TRAY.swap(false, Ordering::SeqCst) {
                app.ensure_tray_icon();
            }
            app.poll_tray_retry();

            if PENDING_TOGGLE_PAUSE.swap(false,Ordering::SeqCst){app.handle_menu_command(CMD_TOGGLE_PAUSE);}
            if REST_KEY.swap(false,Ordering::SeqCst){app.toggle_duty();}
            if OPEN_SETTINGS.swap(false,Ordering::Relaxed){panel::open(&app);}
            if PENDING_TRAY_MENU.swap(false, Ordering::SeqCst){panel::control(&app);}

            app.process_queued_mouse_events();

            let now = Instant::now();
            if !app.duty.active() && app.config.lazy && app.config.economy && !app.paused && !app.hidden_by_fullscreen && next_frame.saturating_duration_since(now)>active_frame_dur && query_cursor_pos()!=app.pointer_pos{
                next_frame=now;
            }
            if now >= next_frame {
                let dt = (now - last_tick).as_secs_f32().clamp(0.001, 0.05);
                last_tick = now;
                app.on_tick(dt);

                let frame_dur = if app.duty.phase==Phase::Sleep {Duration::from_millis(50)} else if app.paused
                    || app.hidden_by_fullscreen
                    || (!app.duty.active() && !app.config.lazy && app.controller.sleep_settled())
                    || (!app.duty.active() && app.config.lazy && app.config.economy && app.now_ms()-app.last_move>180. && (matches!(app.controller.state(),ClipId::Idle|ClipId::Sit) || app.controller.sleep_settled()))
                {
                    sleep_frame_dur
                } else {
                    active_frame_dur
                };
                next_frame += frame_dur;
                if next_frame < now {
                    next_frame = now + frame_dur;
                }
            } else {
                let rem = next_frame - now;
                if app.duty.active() || (app.config.lazy && app.config.economy){
                    let _=MsgWaitForMultipleObjectsEx(None,(rem.as_secs_f64()*1000.).ceil() as u32,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
                }else if rem > Duration::from_millis(2) {
                    let wait_ms = (rem.as_millis() as u32).saturating_sub(1).max(1);
                    let _ = MsgWaitForMultipleObjectsEx(
                        None,
                        wait_ms,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                } else {
                    std::thread::yield_now();
                }
            }
        }

        // Clean shutdown order: unhook mouse hook, unregister hotkey & remove tray icon WHILE hwnd is still valid
        drop(_mouse_hook);
        let _ = UnregisterHotKey(hwnd, duty::HOTKEY_REST_ID);
        drop(app);
        if IsWindow(hwnd).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
        restore_system_cursors();
        CoUninitialize();
    }
    Ok(())
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wparam.0 as u32;
        if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let delta = (info.mouseData >> 16) as i16 as i32;
            if delta != 0 {
                let axis = if msg == WM_MOUSEWHEEL {
                    WheelAxis::Vertical
                } else {
                    WheelAxis::Horizontal
                };
                if let Ok(mut q) = MOUSE_QUEUE.try_lock() {
                    q.push_wheel(WheelSource::MouseHook, axis, delta, monotonic_ms());
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn away_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_msg = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_msg != 0 && msg == taskbar_msg {
        PENDING_RECREATE_TRAY.store(true, Ordering::SeqCst);
        return LRESULT(0);
    }

    match msg {
        WM_INPUT => {
            let mut raw: RAWINPUT = zeroed();
            let mut size = size_of::<RAWINPUT>() as u32;
            let got = GetRawInputData(
                HRAWINPUT(lparam.0 as *mut _),
                RID_INPUT,
                Some(&mut raw as *mut _ as *mut _),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if got != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE.0 {
                let mouse = raw.data.mouse;
                let flags = mouse.Anonymous.Anonymous.usButtonFlags as u32;
                if let Ok(mut q) = MOUSE_QUEUE.lock() {
                    if (flags & RI_MOUSE_LEFT_BUTTON_DOWN) != 0 && q.events.len() < 64 {
                        let (x,y)=query_cursor_pos();q.events.push(RawMouseEvent::LeftDown(x as i32,y as i32));
                    }
                    if (flags & RI_MOUSE_LEFT_BUTTON_UP) != 0 {
                        // Never drop LeftUp even under heavy wheel spam
                        q.events.push(RawMouseEvent::LeftUp);
                    }
                    if (flags & RI_MOUSE_RIGHT_BUTTON_DOWN) != 0 && q.events.len() < 64 {
                        let (x,y)=query_cursor_pos();q.events.push(RawMouseEvent::RightDown(x as i32,y as i32));
                    }
                    if (flags & RI_MOUSE_MIDDLE_BUTTON_DOWN) != 0 && q.events.len() < 64 {
                        let (x,y)=query_cursor_pos();q.events.push(RawMouseEvent::MiddleDown(x as i32,y as i32));
                    }
                    if (flags & RI_MOUSE_WHEEL) != 0 {
                        let d = mouse.Anonymous.Anonymous.usButtonData as i16 as i32;
                        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, d, monotonic_ms());
                    }
                    if (flags & RI_MOUSE_HWHEEL) != 0 {
                        let d = mouse.Anonymous.Anonymous.usButtonData as i16 as i32;
                        q.push_wheel(
                            WheelSource::RawInput,
                            WheelAxis::Horizontal,
                            d,
                            monotonic_ms(),
                        );
                    }
                }
            }
            // Per MSDN WM_INPUT contract, call DefWindowProcW so the system performs cleanup
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TRAYICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event==WM_LBUTTONUP {OPEN_SETTINGS.store(true,Ordering::Relaxed);} else if event==WM_RBUTTONUP {
                PENDING_TRAY_MENU.store(true, Ordering::SeqCst);
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
            LRESULT(1)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = query_cursor_pos();
            if let Ok(mut q) = PET_QUEUE.lock() {
                if q.len() < 32 {
                    q.push(pet_mode::PetInput::Tap(Point { x, y }));
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            PENDING_TRAY_MENU.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = (wparam.0 >> 16) as i16 as i32;
            if delta != 0 {
                if let Ok(mut q) = PET_QUEUE.lock() {
                    if q.len() < 64 {
                        q.push(pet_mode::PetInput::Wheel(delta));
                    }
                }
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 == duty::HOTKEY_REST_ID as usize {
                REST_KEY.store(true, Ordering::SeqCst);
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            restore_system_cursors();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            restore_system_cursors();
            if wparam.0 != 0 {
                SHOULD_QUIT.store(true, Ordering::SeqCst);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let nid = make_tray_nid(hwnd, HICON::default());
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            restore_system_cursors();
            SHOULD_QUIT.store(true, Ordering::SeqCst);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn menu_cmd_to_demo_clip(cmd: u32) -> Option<ClipId> {
    match cmd {
        CMD_ACT_WALK => Some(ClipId::Walk),
        CMD_ACT_RUN => Some(ClipId::Run),
        CMD_ACT_PAW_L => Some(ClipId::PawLeft),
        CMD_ACT_PAW_R => Some(ClipId::PawRight),
        CMD_ACT_PAW_BOTH => Some(ClipId::PawBoth),
        CMD_ACT_STRETCH => Some(ClipId::Stretch),
        CMD_ACT_ROLL => Some(ClipId::Roll),
        CMD_ACT_MEOW => Some(ClipId::Meow),
        CMD_ACT_PURR => Some(ClipId::Purr360),
        CMD_ACT_SPINFALL => Some(ClipId::SpinFall),
        CMD_ACT_LOADING => Some(ClipId::Loading),
        CMD_ACT_SLEEP => Some(ClipId::LieDown),
        CMD_ACT_WAKE => Some(ClipId::Wake),
        _ => None,
    }
}

fn drain_pending_raw_input(hwnd: HWND) {
    unsafe {
        let mut discard = MSG::default();
        while PeekMessageW(&mut discard, hwnd, WM_INPUT, WM_INPUT, PM_REMOVE).as_bool() {
            let _ = DefWindowProcW(
                discard.hwnd,
                discard.message,
                discard.wParam,
                discard.lParam,
            );
        }
    }
}

fn make_tray_nid(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAYICON,
        hIcon: icon,
        ..unsafe { zeroed() }
    };
    let tip = to_wide("PawStep v0.5 dev - 左键/右键点击设置");
    let copy_len = tip.len().min(nid.szTip.len());
    nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
    nid
}

fn query_cursor_pos() -> (f32, f32) {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    (pt.x as f32, pt.y as f32)
}

fn query_virtual_desktop_bounds() -> (f32, f32, f32, f32) {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN) as f32;
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN) as f32;
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(640) as f32;
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(480) as f32;
        (x, y, w, h)
    }
}

fn query_display_refresh_hz() -> u32 {
    unsafe {
        let mut dm: DEVMODEW = zeroed();
        dm.dmSize = size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
            && dm.dmDisplayFrequency >= 30
        {
            return dm.dmDisplayFrequency;
        }
    }
    60
}

fn query_dpi_scale_at(x: i32, y: i32) -> f32 {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() && dpi_x > 0 {
            return (dpi_x as f32 / 96.0).clamp(0.75, 3.0);
        }
    }
    1.0
}

fn away_buffer_dim(dpi_scale: f32) -> u32 {
    let raw = (58.0 * dpi_scale).ceil().max(58.0) as u32;
    (raw + 1) & !1 // even dimension for clean center alignment
}

fn query_monitor_rect_at(x: i32, y: i32) -> (f32, f32, f32, f32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..zeroed()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return (
                mi.rcMonitor.left as f32,
                mi.rcMonitor.top as f32,
                mi.rcMonitor.right as f32,
                mi.rcMonitor.bottom as f32,
            );
        }
    }
    let (vx, vy, vw, vh) = query_virtual_desktop_bounds();
    (vx, vy, vx + vw, vy + vh)
}

fn is_system_cursor_busy() -> bool {
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..zeroed()
        };
        if GetCursorInfo(&mut ci).is_ok() {
            let h_wait = LoadCursorW(None, IDC_WAIT).unwrap_or_default();
            let h_appstarting = LoadCursorW(None, IDC_APPSTARTING).unwrap_or_default();
            return (!h_wait.is_invalid() && ci.hCursor == h_wait)
                || (!h_appstarting.is_invalid() && ci.hCursor == h_appstarting);
        }
    }
    false
}

fn is_fullscreen_app_active() -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            // Only hide for true Direct3D fullscreen games (`QUNS_RUNNING_D3D_FULL_SCREEN`);
            // `QUNS_BUSY` fires spuriously on normal desktops (virtual displays, Focus Assist,
            // maximized borderless apps) and would make the cat disappear.
            return state == QUNS_RUNNING_D3D_FULL_SCREEN;
        }
    }
    false
}

#[path="panel.rs"]
mod panel;

fn pointer_is_arrow() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW,IDC_HAND,CURSOR_SHOWING};
    unsafe {
        let mut ci = CURSORINFO { cbSize:size_of::<CURSORINFO>() as u32, ..zeroed() };
        GetCursorInfo(&mut ci).is_ok() && ci.flags == CURSOR_SHOWING &&
        (ci.hCursor == LoadCursorW(None,IDC_ARROW).unwrap_or_default() ||
         ci.hCursor == LoadCursorW(None,IDC_HAND).unwrap_or_default())
    }
}

fn paint_dot(pm:&mut Pixmap, diameter:u32, style:u8) {
    use tiny_skia::{PathBuilder,Paint,FillRule};
    pm.fill(Color::TRANSPARENT);
    let c = (pm.width()/2) as f32 + 0.5;
    let black = [14,15,19]; let white = [255,255,255];
    let mut disk = |r:f32, [red,green,blue]:[u8;3]| {
        let mut p=Paint::default();
        p.anti_alias=true;
        p.set_color_rgba8(red,green,blue,255);
        let circle=PathBuilder::from_circle(c,c,r).unwrap();
        pm.fill_path(&circle,&p,FillRule::Winding,Transform::identity(),None);
    };
    let r=diameter as f32/2.;
    if style<2 { disk(r+(r*0.32).max(1.),if style==0 {white}else{black}); }
    disk(r,if style==0 || style==2 {black}else{white});
}

#[test]
fn dot_styles(){
    for d in [3,7,15,41] {
        for style in 0..4 {
            let mut pm=Pixmap::new(65,65).unwrap();
            paint_dot(&mut pm,d,style);
            let px=|x:usize,y:usize|pm.pixels()[y*65+x];
            assert_eq!(px(0,0).alpha(),0);
            assert_eq!(px(32,32).red()>200,style==1||style==3);
            assert!(px(32+d as usize/2,32).alpha()>100);
        }
    }
}
fn create_hidden_cursor() -> Result<HICON, String> {
    let pm = Pixmap::new(16, 16).ok_or("pixmap failed")?;
    create_hicon_from_pixmap(&pm, false, 8, 8)
}

fn create_hicon_from_pixmap(
    pm: &Pixmap,
    is_icon: bool,
    hotspot_x: u32,
    hotspot_y: u32,
) -> Result<HICON, String> {
    let w = pm.width();
    let h = pm.height();
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..zeroed()
            },
            ..zeroed()
        };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let hdc = CreateCompatibleDC(HDC::default());
        let hbm_color = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| format!("CreateDIBSection(icon) failed: {e}"))?;
        let _ = DeleteDC(hdc);

        let src = pm.data();
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, src.len());
        for (s, d) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<4>().0.iter_mut())
        {
            let a = s[3];
            if a == 0 {
                d.copy_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            } else {
                let af = a as f32 / 255.0;
                d[0] = ((s[2] as f32 / af).min(255.0)) as u8;
                d[1] = ((s[1] as f32 / af).min(255.0)) as u8;
                d[2] = ((s[0] as f32 / af).min(255.0)) as u8;
                d[3] = a;
            }
        }

        // Win32 CreateBitmap 1-bit monochrome scanlines require 16-bit (2-byte) WORD alignment
        let mask_stride = (w.div_ceil(16) * 2) as usize;
        let mut mask_bytes = vec![0xFFu8; mask_stride * h as usize];
        for y in 0..h {
            for x in 0..w {
                let alpha = src[((y * w + x) * 4 + 3) as usize];
                if alpha > 0 {
                    let byte_idx = y as usize * mask_stride + (x / 8) as usize;
                    let bit = 7 - (x % 8);
                    mask_bytes[byte_idx] &= !(1u8 << bit);
                }
            }
        }
        let hbm_mask = CreateBitmap(w as i32, h as i32, 1, 1, Some(mask_bytes.as_ptr() as *const _));

        let ii = ICONINFO {
            fIcon: is_icon.into(),
            xHotspot: hotspot_x,
            yHotspot: hotspot_y,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let res = CreateIconIndirect(&ii).map_err(|e| format!("CreateIconIndirect failed: {e}"));
        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        let _ = DeleteObject(HGDIOBJ(hbm_mask.0));
        res
    }
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "PawStep";

fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let val = to_wide(RUN_VALUE);
        let exists = RegQueryValueExW(hkey, PCWSTR(val.as_ptr()), None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

fn set_autostart(enable: bool) {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        let val = to_wide(RUN_VALUE);
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let quoted = format!("\"{}\"", exe.display());
                let wide = to_wide(&quoted);
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                let _ = RegSetValueExW(hkey, PCWSTR(val.as_ptr()), 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val.as_ptr()));
        }
        let _ = RegCloseKey(hkey);
    }
}

#[cfg(test)]
mod win_tests {
    use super::*;
    use crate::clips::{eval_clip, DEFAULT_HEADING};

    #[test]
    fn win32_gdi_layered_buffer_icons_and_queries_work_live() {
        // 1. Live Win32 display/cursor queries
        let (vx, vy, vw, vh) = query_virtual_desktop_bounds();
        assert!(vw >= 640.0 && vh >= 480.0, "virtual screen too small: {vw}x{vh}");
        let (ml, mt, mr, mb) = query_monitor_rect_at(vx as i32 + 10, vy as i32 + 10);
        assert!(mr > ml && mb > mt, "invalid monitor rect: ({ml},{mt},{mr},{mb})");
        let dpi = query_dpi_scale_at(0, 0);
        assert!((0.75..=3.0).contains(&dpi), "unexpected dpi {dpi}");
        let hz = query_display_refresh_hz();
        assert!(hz >= 30, "unexpected refresh rate {hz}");
        let _busy = is_system_cursor_busy();

        // 2. Live LayeredBuffer GDI DIB allocation, render, and BGRA blit
        let mut buf = LayeredBuffer::new(280, 286).expect("LayeredBuffer::new failed");
        let mut renderer = CatRenderer::new();
        let mut pose = eval_clip(ClipId::Meow, 0.4, DEFAULT_HEADING);
        pose.root.yaw += DEFAULT_HEADING;
        renderer.draw(
            &mut buf.pixmap,
            &pose,
            DrawOpts {
                x: ANCHOR_X,
                y: ANCHOR_Y,
                scale: 1.0,
                coat: CoatKind::Orange,
                ..DrawOpts::default()
            },
            Transform::identity(),
        );
        buf.blit_pixmap_to_dib();
        let dib_bytes = unsafe {
            std::slice::from_raw_parts(buf.bits, (buf.width * buf.height * 4) as usize)
        };
        assert!(
            dib_bytes.as_chunks::<4>().0.iter().any(|px| px[3] > 200),
            "DIB must contain opaque cat pixels"
        );

        // 3. Dedicated away-dot buffer + centered draw
        let adim = away_buffer_dim(dpi);
        let mut abuf = LayeredBuffer::new(adim, adim).expect("away LayeredBuffer failed");
        draw_away_dot_centered(&mut abuf.pixmap, dpi, 0.25, 0.5, 1.0);
        abuf.blit_pixmap_to_dib();
        assert!(abuf.pixmap.pixels().iter().any(|p| p.alpha() > 20));

        // 4. Live HICON / cursor creation (including odd-byte-width 24x24 WORD-aligned mask test)
        unsafe {
            let hid = create_hidden_cursor().expect("create_hidden_cursor failed");
            assert!(!hid.is_invalid());
            let _ = DestroyIcon(hid);

            let icon24 = create_hicon_from_pixmap(&render_tray_icon(24), true, 0, 0)
                .expect("24x24 WORD-aligned icon failed");
            assert!(!icon24.is_invalid());
            let _ = DestroyIcon(icon24);

            let icon32 = create_hicon_from_pixmap(&render_tray_icon(32), true, 0, 0)
                .expect("32x32 icon failed");
            assert!(!icon32.is_invalid());
            let _ = DestroyIcon(icon32);
        }

        // 5. Live COM VolumeWatcher acquisition & stability (must not spuriously report change)
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut vw = VolumeWatcher::new();
            assert!(vw.poll_change().is_none(), "initial baseline poll must not emit meow");
            assert!(vw.poll_change().is_none(), "unchanged volume must not emit meow");
            CoUninitialize();
        }

        // 6. TaskbarCreated message registration returns valid system range (0xC000..=0xFFFF)
        unsafe {
            let msg_id = RegisterWindowMessageW(PCWSTR(to_wide("TaskbarCreated").as_ptr()));
            assert!(
                (0xC000..=0xFFFF).contains(&msg_id),
                "unexpected TaskbarCreated message id: {msg_id:#x}"
            );
        }

        // 7. Live WH_MOUSE_LL install & RAII unhook works cleanly
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None)
                .expect("GetModuleHandleW failed")
                .into();
            let hook = MouseHookGuard::install(hinst);
            assert!(hook.is_some(), "WH_MOUSE_LL hook installation failed");
            drop(hook);

            // 8. Live drain_pending_raw_input drops queued WM_INPUT without dropping other messages,
            //    and MsgWaitForMultipleObjectsEx(MWMO_INPUTAVAILABLE) wakes immediately on unread input
            let cls = to_wide("CatCursorTestQueueWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(away_wnd_proc),
                hInstance: hinst,
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..zeroed()
            };
            RegisterClassW(&wc);
            let test_hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("TestQueue").as_ptr()),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinst,
                None,
            )
            .expect("test window creation failed");

            let keep_msg = WM_APP + 42;
            use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
            let _ = PostMessageW(test_hwnd, WM_INPUT, WPARAM(0), LPARAM(0));
            let _ = PostMessageW(test_hwnd, keep_msg, WPARAM(0), LPARAM(0));
            drain_pending_raw_input(test_hwnd);

            let t0 = Instant::now();
            let _ = MsgWaitForMultipleObjectsEx(None, 250, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            assert!(
                t0.elapsed() < Duration::from_millis(80),
                "MsgWaitForMultipleObjectsEx(MWMO_INPUTAVAILABLE) must wake immediately on unread message"
            );

            let mut m = MSG::default();
            let mut saw_keep = false;
            let mut saw_raw = false;
            while PeekMessageW(&mut m, test_hwnd, 0, 0, PM_REMOVE).as_bool() {
                if m.message == keep_msg {
                    saw_keep = true;
                }
                if m.message == WM_INPUT {
                    saw_raw = true;
                }
            }
            let _ = DestroyWindow(test_hwnd);
            assert!(!saw_raw, "drain_pending_raw_input must remove queued WM_INPUT");
            assert!(saw_keep, "drain_pending_raw_input must preserve non-WM_INPUT messages");
        }
    }

    #[test]
    fn wheel_dedup_prevents_double_trigger_and_preserves_touchpad_and_uipi_fallback() {
        let mut q = MouseQueueState::new();

        // 1. Physical mouse: WH_MOUSE_LL followed by WM_INPUT within window -> single event
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 100);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 104);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-120)]);
        q.events.clear();

        // 2. Physical mouse in reversed arrival order (WM_INPUT before WH_MOUSE_LL) -> single event
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, 120, 200);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, 120, 206);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(120)]);
        q.events.clear();

        // 3. Rapid 3-notch physical mouse spin (interleaved arrival) -> exact total (-360)
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 300);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 306);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 308);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 312);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 314);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 317);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-360)]);
        q.events.clear();

        // 4. Precision Touchpad two-finger scroll (WH_MOUSE_LL only, rapid small deltas) -> never dropped
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -24, 500);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -24, 508);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 516);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -24, 524);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-102)]);
        q.events.clear();

        // 5. Elevated (UIPI) window fallback (WM_INPUT only) -> preserved
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 700);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 720);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-240)]);
        q.events.clear();

        // 6. Vertical & Horizontal axes are independent; same-axis direction reversal not conflated
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 900);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Horizontal, -120, 902);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 905);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Horizontal, -120, 906);
        assert_eq!(
            q.events,
            vec![RawMouseEvent::Wheel(-120), RawMouseEvent::HWheel(-120)]
        );
        q.events.clear();

        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 1100);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, 120, 1105);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 1107);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, 120, 1109);
        // -120 + 120 coalesced into single Wheel(0), proving neither raw event double-counted
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(0)]);
        q.events.clear();

        // 7. Events separated by > dedup window are distinct, and zero deltas are ignored
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -120, 1300);
        q.push_wheel(
            WheelSource::RawInput,
            WheelAxis::Vertical,
            -120,
            1300 + WHEEL_DEDUP_WINDOW_MS + 10,
        );
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, 0, 1400);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-240)]);
        q.events.clear();

        // 8. Smooth-scroll / third-party mouse driver splitting raw -120 into four -30 hook deltas
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 2000);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2002);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2010);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2018);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2026);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-120)]);
        q.events.clear();

        // Reversed order: first -30 arrives on hook, then raw -120, then remaining three -30
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2200);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 2202);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2210);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2218);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -30, 2226);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-120)]);
        q.events.clear();

        // 2-notch smooth scroll: two -60 hook deltas paired against each -120 raw notch -> exact -240
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -60, 2400);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -60, 2406);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 2409);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -60, 2414);
        q.push_wheel(WheelSource::MouseHook, WheelAxis::Vertical, -60, 2420);
        q.push_wheel(WheelSource::RawInput, WheelAxis::Vertical, -120, 2422);
        assert_eq!(q.events, vec![RawMouseEvent::Wheel(-240)]);
    }
}
