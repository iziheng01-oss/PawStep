use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    EnumDisplaySettingsW, MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB,
    BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DEVMODEW, DIB_RGB_COLORS, ENUM_CURRENT_SETTINGS,
    HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, PlaySoundW, SND_ASYNC,
    SND_MEMORY, SND_NODEFAULT,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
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
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL,
};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NOTIFYICONDATAW, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CopyIcon, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorInfo, GetCursorPos,
    LoadCursorW, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetSystemCursor, SetWindowPos, ShowWindow, SystemParametersInfoW, TrackPopupMenu,
    TranslateMessage, CURSORINFO, HCURSOR, HICON, HMENU, HWND_TOPMOST, ICONINFO, IDC_APPSTARTING,
    IDC_WAIT, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, OCR_HAND,
    OCR_NORMAL, PM_REMOVE, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP,
    RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_WHEEL, SPIF_SENDCHANGE,
    SPI_SETCURSORS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, ULW_ALPHA, UpdateLayeredWindow, WM_APP,
    WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_INPUT, WM_LBUTTONUP, WM_NULL, WM_QUERYENDSESSION,
    WM_QUIT, WM_RBUTTONUP, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::config::{AppConfig, CursorMode};
use crate::render::{render_cat, render_tray_icon, ANCHOR_X, ANCHOR_Y, CANVAS_LOGICAL};
use crate::sound::SoundBank;
use crate::state::{CatAnim, CatState, SoundEvent};

const WM_TRAYICON: u32 = WM_APP + 1;
const HOTKEY_PAUSE: i32 = 1;

// Tray Menu Command IDs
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
const CMD_TEST_MEOW: u32 = 501;
const CMD_TEST_STRETCH: u32 = 502;
const CMD_TEST_DIZZY: u32 = 503;
const CMD_TEST_SLEEP: u32 = 504;
const CMD_TOGGLE_PAUSE: u32 = 601;
const CMD_QUIT: u32 = 999;

/// Lock-free flags bridged between `wnd_proc` and the main loop.
/// Eliminates ALL `RefCell` re-entrancy crashes when `TrackPopupMenu` runs its modal loop!
static CURSOR_REPLACED: AtomicBool = AtomicBool::new(false);
static PENDING_TRAY_MENU: AtomicBool = AtomicBool::new(false);
static PENDING_TOGGLE_PAUSE: AtomicBool = AtomicBool::new(false);
static SHOULD_QUIT: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy)]
enum RawMouseEvent {
    LeftDown,
    LeftUp,
    RightDown,
    MiddleDown,
    Wheel(i16),
}

static MOUSE_QUEUE: Mutex<Vec<RawMouseEvent>> = Mutex::new(Vec::new());

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Guaranteed restoration of standard Windows cursors (safe from anywhere including panic hook).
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
    size: u32,
    pixmap: Pixmap,
}

impl LayeredBuffer {
    fn new(size: u32) -> Result<Self, String> {
        unsafe {
            let hdc = CreateCompatibleDC(HDC::default());
            if hdc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size as i32,
                    biHeight: -(size as i32), // top-down 32-bit DIB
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
            let pixmap = Pixmap::new(size, size).ok_or("Pixmap allocation failed")?;
            Ok(Self {
                hdc,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
                size,
                pixmap,
            })
        }
    }

    fn blit_pixmap_to_dib(&mut self) {
        let src = self.pixmap.data();
        unsafe {
            let dst = std::slice::from_raw_parts_mut(self.bits, src.len());
            // Premultiplied RGBA -> premultiplied BGRA
            for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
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

struct VolumeWatcher {
    endpoint: Option<IAudioEndpointVolume>,
    last_vol: Option<f32>,
    last_mute: Option<bool>,
    recheck_ticks: u32,
}

impl VolumeWatcher {
    fn new() -> Self {
        let mut w = Self {
            endpoint: None,
            last_vol: None,
            last_mute: None,
            recheck_ticks: 0,
        };
        w.acquire_endpoint();
        w
    }

    fn acquire_endpoint(&mut self) {
        unsafe {
            let enumerator: Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL);
            if let Ok(en) = enumerator {
                if let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                    if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        self.endpoint = Some(vol);
                        return;
                    }
                }
            }
            self.endpoint = None;
        }
    }

    fn poll_changed(&mut self) -> bool {
        self.recheck_ticks = self.recheck_ticks.wrapping_add(1);
        if self.endpoint.is_none() || self.recheck_ticks % 40 == 0 {
            self.acquire_endpoint();
        }
        let Some(ref ep) = self.endpoint else {
            return false;
        };
        unsafe {
            let Ok(v) = ep.GetMasterVolumeLevelScalar() else {
                self.endpoint = None;
                return false;
            };
            let m = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let changed = match (self.last_vol, self.last_mute) {
                (Some(pv), Some(pm)) => (v - pv).abs() > 0.006 || m != pm,
                _ => false,
            };
            self.last_vol = Some(v);
            self.last_mute = Some(m);
            changed
        }
    }
}

struct WinApp {
    hwnd: HWND,
    config: AppConfig,
    cat: CatState,
    sounds: SoundBank,
    buffer: LayeredBuffer,
    tray_icon: HICON,
    dot_cursor_template: Option<HICON>,
    hidden_cursor_template: Option<HICON>,
    h_wait: HCURSOR,
    h_appstarting: HCURSOR,
    volume: VolumeWatcher,
    frame_counter: u64,
    dpi_scale: f32,
    system_busy: bool,
    paused: bool,
    hidden_by_fullscreen: bool,
    visible: bool,
    show_bones: bool,
    last_mode_applied: CursorMode,
}

impl WinApp {
    fn new(hwnd: HWND, config: AppConfig) -> Result<Self, String> {
        let (sx, sy) = query_cursor_pos();
        let dpi_scale = query_dpi_scale_at(sx as i32, sy as i32);
        let total_scale = (config.scale * dpi_scale).clamp(0.5, 4.0);
        // Add +2px headroom so subpixel fractional translation never clips canvas edges
        let px_size = (CANVAS_LOGICAL * total_scale).ceil().max(64.0) as u32 + 2;

        let buffer = LayeredBuffer::new(px_size)?;
        let tray_icon = create_hicon_from_pixmap(&render_tray_icon(32), true, 0, 0)?;
        let dot_cursor_template = create_dot_cursor().ok();
        let hidden_cursor_template = create_hidden_cursor().ok();

        let (h_wait, h_appstarting) = unsafe {
            (
                LoadCursorW(None, IDC_WAIT).unwrap_or_default(),
                LoadCursorW(None, IDC_APPSTARTING).unwrap_or_default(),
            )
        };

        let mut app = Self {
            hwnd,
            config,
            cat: CatState::new(sx, sy),
            sounds: SoundBank::generate(),
            buffer,
            tray_icon,
            dot_cursor_template,
            hidden_cursor_template,
            h_wait,
            h_appstarting,
            volume: VolumeWatcher::new(),
            frame_counter: 0,
            dpi_scale,
            system_busy: false,
            paused: false,
            hidden_by_fullscreen: false,
            visible: true,
            show_bones: false,
            last_mode_applied: CursorMode::Follow,
        };

        app.add_tray_icon();
        app.sync_cursor_replacement();
        Ok(app)
    }

    fn total_scale(&self) -> f32 {
        (self.config.scale * self.dpi_scale).clamp(0.5, 4.0)
    }

    fn ensure_buffer_size(&mut self) {
        let want = (CANVAS_LOGICAL * self.total_scale()).ceil().max(64.0) as u32 + 2;
        if self.buffer.size != want {
            if let Ok(new_buf) = LayeredBuffer::new(want) {
                self.buffer = new_buf;
            }
        }
    }

    fn add_tray_icon(&self) {
        let mut nid = make_tray_nid(self.hwnd, self.tray_icon);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &mut nid);
        }
    }

    fn remove_tray_icon(&self) {
        let mut nid = make_tray_nid(self.hwnd, self.tray_icon);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &mut nid);
        }
    }

    fn sync_cursor_replacement(&mut self) {
        let active = !self.paused && !self.hidden_by_fullscreen;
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

        // Reapply if not currently replaced OR if user switched between ReplaceDot <-> HideCursor
        if !CURSOR_REPLACED.load(Ordering::SeqCst) || self.last_mode_applied != desired_mode {
            let template = match desired_mode {
                CursorMode::ReplaceDot => self.dot_cursor_template,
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

    fn set_visibility(&mut self, show: bool) {
        if self.visible == show {
            return;
        }
        self.visible = show;
        unsafe {
            let _ = ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        self.sync_cursor_replacement();
    }

    fn process_queued_mouse_events(&mut self) {
        let events: Vec<RawMouseEvent> = if let Ok(mut q) = MOUSE_QUEUE.lock() {
            if q.is_empty() {
                return;
            }
            q.drain(..).collect()
        } else {
            return;
        };

        if self.paused || self.hidden_by_fullscreen {
            return;
        }
        let scale = self.total_scale();
        for ev in events {
            match ev {
                RawMouseEvent::LeftDown => self.cat.on_left_down(scale),
                RawMouseEvent::LeftUp => self.cat.on_left_up(),
                RawMouseEvent::RightDown => self.cat.on_right_down(scale),
                RawMouseEvent::MiddleDown => self.cat.on_middle_down(scale),
                RawMouseEvent::Wheel(d) => self.cat.on_wheel(d),
            }
        }
    }

    fn on_tick(&mut self, dt: f32) {
        self.frame_counter = self.frame_counter.wrapping_add(1);

        if self.frame_counter % 45 == 0 {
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

        if self.frame_counter % 20 == 0 {
            let new_dpi = query_dpi_scale_at(cx as i32, cy as i32);
            if (new_dpi - self.dpi_scale).abs() > 0.01 {
                self.dpi_scale = new_dpi;
                self.ensure_buffer_size();
            }
        }

        if self.frame_counter % 8 == 0 {
            self.system_busy = is_system_cursor_busy(self.h_wait, self.h_appstarting);
        }

        if self.frame_counter % 9 == 0 && self.volume.poll_changed() {
            self.cat.trigger_meow();
        }

        let total_scale = self.total_scale();
        self.cat.update(
            dt,
            cx,
            cy,
            self.system_busy,
            self.config.cursor_mode,
            total_scale,
        );

        if let Some(snd) = self.cat.pending_sound.take() {
            self.play_sound(snd);
        }

        // True subpixel positioning: floor window coordinate + fractional pixel offset inside canvas!
        let exact_x = self.cat.x - ANCHOR_X * total_scale;
        let exact_y = self.cat.y - ANCHOR_Y * total_scale;
        let win_x = exact_x.floor() as i32;
        let win_y = exact_y.floor() as i32;
        let sub_x = (exact_x - win_x as f32).clamp(0.0, 1.0);
        let sub_y = (exact_y - win_y as f32).clamp(0.0, 1.0);

        render_cat(
            &mut self.buffer.pixmap,
            &self.cat,
            total_scale,
            sub_x,
            sub_y,
            self.config.click_ripple,
            self.show_bones,
        );
        self.buffer.blit_pixmap_to_dib();

        let pt_dst = POINT { x: win_x, y: win_y };
        let pt_src = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: self.buffer.size as i32,
            cy: self.buffer.size as i32,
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

            // Periodically re-assert topmost gently (avoid fighting while sleeping)
            if self.frame_counter % 120 == 0 && self.cat.anim != CatAnim::Sleep {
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
    }

    fn play_sound(&self, evt: SoundEvent) {
        if !self.config.sound_enabled {
            return;
        }
        let bytes = match evt {
            SoundEvent::Meow => &self.sounds.meow,
            SoundEvent::Purr => &self.sounds.purr,
            SoundEvent::Dizzy => &self.sounds.dizzy,
        };
        unsafe {
            let _ = PlaySoundW(
                PCWSTR(bytes.as_ptr() as *const u16),
                HINSTANCE::default(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    /// Runs completely outside `wnd_proc` with ZERO RefCell borrows held -> zero freeze/crash!
    fn show_tray_menu(&mut self) {
        // Temporarily restore standard Windows arrow so clicking tray menu items is effortless
        restore_system_cursors();
        self.last_mode_applied = CursorMode::Follow;

        let chosen_cmd = unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                self.sync_cursor_replacement();
                return;
            };
            let Ok(mode_menu) = CreatePopupMenu() else {
                let _ = DestroyMenu(menu);
                self.sync_cursor_replacement();
                return;
            };
            append_check(
                mode_menu,
                CMD_MODE_DOT,
                "极简小黑点协同 (推荐)",
                self.config.cursor_mode == CursorMode::ReplaceDot,
            );
            append_check(
                mode_menu,
                CMD_MODE_HIDE,
                "纯小猫模式 (隐藏主箭头)",
                self.config.cursor_mode == CursorMode::HideCursor,
            );
            append_check(
                mode_menu,
                CMD_MODE_FOLLOW,
                "保留系统原箭头",
                self.config.cursor_mode == CursorMode::Follow,
            );

            let Ok(size_menu) = CreatePopupMenu() else {
                let _ = DestroyMenu(mode_menu);
                let _ = DestroyMenu(menu);
                self.sync_cursor_replacement();
                return;
            };
            let scales = [
                (CMD_SCALE_075, 0.75f32, "小 (0.75x)"),
                (CMD_SCALE_100, 1.00f32, "标准 (1.0x)"),
                (CMD_SCALE_135, 1.35f32, "大 (1.35x)"),
                (CMD_SCALE_175, 1.75f32, "超大 (1.75x)"),
            ];
            for (id, s, label) in scales {
                append_check(size_menu, id, label, (self.config.scale - s).abs() < 0.08);
            }

            let Ok(test_menu) = CreatePopupMenu() else {
                let _ = DestroyMenu(size_menu);
                let _ = DestroyMenu(mode_menu);
                let _ = DestroyMenu(menu);
                self.sync_cursor_replacement();
                return;
            };
            let _ = AppendMenuW(test_menu, MF_STRING, CMD_TEST_MEOW as usize, PCWSTR(to_wide("喵一声! (Meow)").as_ptr()));
            let _ = AppendMenuW(test_menu, MF_STRING, CMD_TEST_STRETCH as usize, PCWSTR(to_wide("伸懒腰 (Stretch)").as_ptr()));
            let _ = AppendMenuW(test_menu, MF_STRING, CMD_TEST_DIZZY as usize, PCWSTR(to_wide("转圈摔倒! (Dizzy)").as_ptr()));
            let _ = AppendMenuW(test_menu, MF_STRING, CMD_TEST_SLEEP as usize, PCWSTR(to_wide("打盹睡觉 (Sleep)").as_ptr()));

            let _ = AppendMenuW(menu, MF_POPUP, mode_menu.0 as usize, PCWSTR(to_wide("鼠标指针配合").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, size_menu.0 as usize, PCWSTR(to_wide("调整大小").as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            append_check(menu, CMD_TOGGLE_RIPPLE, "点击波纹特效", self.config.click_ripple);
            append_check(menu, CMD_TOGGLE_SOUND, "喵叫与音效", self.config.sound_enabled);
            append_check(menu, CMD_TOGGLE_FULLSCREEN, "全屏游戏自动隐藏", self.config.pause_in_fullscreen);
            append_check(menu, CMD_TOGGLE_BONES, "显示 3D 骨架 (Show Bones)", self.show_bones);
            let _ = AppendMenuW(menu, MF_POPUP, test_menu.0 as usize, PCWSTR(to_wide("互动彩蛋测试").as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            append_check(menu, CMD_TOGGLE_AUTOSTART, "开机自启动", is_autostart_enabled());
            let pause_label = if self.paused {
                "恢复小猫 (Ctrl+Alt+P)"
            } else {
                "暂停小猫 (Ctrl+Alt+P)"
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_PAUSE as usize, PCWSTR(to_wide(pause_label).as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, PCWSTR(to_wide("退出 Cat Cursor").as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);

            if cmd.as_bool() {
                Some(cmd.0 as u32)
            } else {
                None
            }
        };

        // Drain any mouse clicks produced while clicking the popup menu so the cat doesn't misfire
        if let Ok(mut q) = MOUSE_QUEUE.lock() {
            q.clear();
        }

        if let Some(cmd) = chosen_cmd {
            self.handle_menu_command(cmd);
        }
        // Re-sync cursor mode after menu closes
        if !SHOULD_QUIT.load(Ordering::SeqCst) {
            self.sync_cursor_replacement();
        }
    }

    fn handle_menu_command(&mut self, cmd: u32) {
        match cmd {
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
            CMD_TEST_MEOW => {
                self.paused = false;
                self.cat.trigger_meow();
                if let Some(snd) = self.cat.pending_sound.take() {
                    self.play_sound(snd);
                }
            }
            CMD_TEST_STRETCH => {
                self.paused = false;
                self.cat.trigger_stretch();
            }
            CMD_TEST_DIZZY => {
                self.paused = false;
                self.cat.trigger_dizzy();
                if let Some(snd) = self.cat.pending_sound.take() {
                    self.play_sound(snd);
                }
            }
            CMD_TEST_SLEEP => {
                self.paused = false;
                self.cat.trigger_sleep();
            }
            CMD_TOGGLE_PAUSE => {
                self.paused = !self.paused;
                self.set_visibility(!self.paused && !self.hidden_by_fullscreen);
            }
            CMD_QUIT => {
                SHOULD_QUIT.store(true, Ordering::SeqCst);
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
            _ => {}
        }
    }

    fn set_scale(&mut self, scale: f32) {
        self.config.scale = scale;
        self.config.save();
        self.ensure_buffer_size();
    }
}

impl Drop for WinApp {
    fn drop(&mut self) {
        restore_system_cursors();
        self.remove_tray_icon();
        unsafe {
            let _ = DestroyIcon(self.tray_icon);
            if let Some(dot) = self.dot_cursor_template {
                let _ = DestroyIcon(dot);
            }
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
    let _cursor_guard = CursorGuard;
    let _timer_guard = TimerPeriodGuard::new();

    unsafe {
        // Single-instance check
        let mutex_name = to_wide("Local\\CatCursorDesktopPetSingleton");
        let _mutex = CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr()));
        if windows::Win32::Foundation::GetLastError()
            == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
        {
            return Ok(());
        }

        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let hinstance: HINSTANCE = GetModuleHandleW(None)
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?
            .into();

        let class_name = to_wide("CatCursorOverlayClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..zeroed()
        };
        RegisterClassW(&wc);

        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        let hwnd = CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(to_wide("Cat Cursor").as_ptr()),
            WS_POPUP,
            0,
            0,
            162,
            162,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        let mut app = WinApp::new(hwnd, config)?;

        // Global Raw Input mouse listener (no WH_MOUSE_LL hook!)
        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        let _ = RegisterRawInputDevices(&[rid], size_of::<RAWINPUTDEVICE>() as u32);

        // Global pause/restore hotkey: Ctrl+Alt+P
        let _ = RegisterHotKey(hwnd, HOTKEY_PAUSE, MOD_CONTROL | MOD_ALT, b'P' as u32);

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        // Match display refresh rate (60..=120 Hz) for ultra-smooth zero-jitter animation!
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
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if SHOULD_QUIT.load(Ordering::SeqCst) {
                break;
            }

            if PENDING_TOGGLE_PAUSE.swap(false, Ordering::SeqCst) {
                app.paused = !app.paused;
                app.set_visibility(!app.paused && !app.hidden_by_fullscreen);
            }

            if PENDING_TRAY_MENU.swap(false, Ordering::SeqCst) {
                app.show_tray_menu();
                last_tick = Instant::now();
                next_frame = last_tick;
                if SHOULD_QUIT.load(Ordering::SeqCst) {
                    break;
                }
            }

            app.process_queued_mouse_events();

            let now = Instant::now();
            if now >= next_frame {
                let dt = (now - last_tick).as_secs_f32().clamp(0.001, 0.04);
                last_tick = now;
                app.on_tick(dt);

                let frame_dur = if app.paused || app.hidden_by_fullscreen || app.cat.anim == CatAnim::Sleep {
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
                if rem > Duration::from_millis(2) {
                    std::thread::sleep(rem - Duration::from_millis(1));
                } else {
                    std::thread::yield_now();
                }
            }
        }

        let _ = UnregisterHotKey(hwnd, HOTKEY_PAUSE);
        drop(app);
        restore_system_cursors();
        CoUninitialize();
    }
    Ok(())
}

/// Pure lock-free / queue-only WndProc: ZERO RefCell borrows, ZERO modal calls inside WndProc!
unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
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
                    if q.len() < 32 {
                        if (flags & RI_MOUSE_LEFT_BUTTON_DOWN) != 0 {
                            q.push(RawMouseEvent::LeftDown);
                        }
                        if (flags & RI_MOUSE_LEFT_BUTTON_UP) != 0 {
                            q.push(RawMouseEvent::LeftUp);
                        }
                        if (flags & RI_MOUSE_RIGHT_BUTTON_DOWN) != 0 {
                            q.push(RawMouseEvent::RightDown);
                        }
                        if (flags & RI_MOUSE_MIDDLE_BUTTON_DOWN) != 0 {
                            q.push(RawMouseEvent::MiddleDown);
                        }
                        if (flags & RI_MOUSE_WHEEL) != 0 {
                            q.push(RawMouseEvent::Wheel(
                                mouse.Anonymous.Anonymous.usButtonData as i16,
                            ));
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAYICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == WM_LBUTTONUP {
                PENDING_TRAY_MENU.store(true, Ordering::SeqCst);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_PAUSE {
                PENDING_TOGGLE_PAUSE.store(true, Ordering::SeqCst);
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            restore_system_cursors();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            restore_system_cursors();
            SHOULD_QUIT.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_DESTROY => {
            restore_system_cursors();
            SHOULD_QUIT.store(true, Ordering::SeqCst);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// =============================================================================
// Win32 Helpers
// =============================================================================

fn append_check(menu: HMENU, id: u32, label: &str, checked: bool) {
    let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    let w = to_wide(label);
    unsafe {
        let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(w.as_ptr()));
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
    let tip = to_wide("Cat Cursor - 左键/右键点击设置");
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

fn is_system_cursor_busy(h_wait: HCURSOR, h_appstarting: HCURSOR) -> bool {
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..zeroed()
        };
        if GetCursorInfo(&mut ci).is_ok() {
            return ci.hCursor == h_wait || ci.hCursor == h_appstarting;
        }
    }
    false
}

fn is_fullscreen_app_active() -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            return state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_BUSY;
        }
    }
    false
}

/// Crisp 16x16 precision dot cursor (tiny dark core + crisp white ring) for seamless cat cooperation!
fn create_dot_cursor() -> Result<HICON, String> {
    let mut pm = Pixmap::new(16, 16).ok_or("pixmap failed")?;
    let cx = 8.0f32;
    let cy = 8.0f32;
    for y in 0..16u32 {
        for x in 0..16u32 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            let col = if d <= 2.3 {
                tiny_skia::Color::from_rgba8(18, 20, 26, 250)
            } else if d <= 3.7 {
                tiny_skia::Color::from_rgba8(255, 255, 255, 240)
            } else {
                continue;
            };
            pm.pixels_mut()[(y * 16 + x) as usize] = col.premultiply().to_color_u8();
        }
    }
    create_hicon_from_pixmap(&pm, false, 8, 8)
}

/// Fully transparent 16x16 cursor for HideCursor mode (cat-only visual like the web playground).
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
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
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

        // Standard Win32 AND mask: for transparent cursors (all alpha==0), AND mask must be 0xFF!
        let mut mask_bytes = vec![0xFFu8; ((w + 7) / 8 * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let alpha = src[((y * w + x) * 4 + 3) as usize];
                if alpha > 0 {
                    let byte_idx = (y * ((w + 7) / 8) + x / 8) as usize;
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
const RUN_VALUE: &str = "CatCursor";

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
