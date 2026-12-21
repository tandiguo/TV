//! Windows 原生互操作：圆角、分层窗口、窗口归属、位置尺寸、光标。

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_HWNDPARENT,
    GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOREDRAW, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,};

fn h(hwnd: isize) -> HWND {
    hwnd as isize as HWND
}

const WS_EX_LAYERED: isize = 0x0008_0000;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_TRANSPARENT: isize = 0x0000_0020;

// ---- 滚轮钩子：Windows 把 WM_MOUSEWHEEL 发给焦点窗口，控制条拿不到，
// ---- 所以装一个低级鼠标钩子，光标压在控制条上时由我们自己吃掉滚轮。
static HOOK_BAR: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static HOOK_STEPS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// 抽屉里的左键点击（实测 tao 不会把该窗口的 WM_LBUTTONDOWN 投递出来，只能自己抓）
static SIDE_CLICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SIDE_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static SIDE_Y: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// 画面区域被点了一下（用来顺手收起抽屉）
static VIDEO_CLICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static HOOK_VIDEO: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// 抽屉面板的精确矩形（物理像素）。窗口矩形比面板大一圈时以这个为准，
/// 否则点在控制条上也会被当成点在抽屉里。
static SR_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static SR_Y: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static SR_W: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static SR_H: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

use std::sync::atomic::Ordering as AO;

fn point_in_side(p: POINT) -> bool {
    let w = SR_W.load(AO::Relaxed);
    let hgt = SR_H.load(AO::Relaxed);
    if w <= 0 || hgt <= 0 {
        return false;
    }
    let x = SR_X.load(AO::Relaxed);
    let y = SR_Y.load(AO::Relaxed);
    p.x >= x && p.x < x + w && p.y >= y && p.y < y + hgt
}

/// 主循环摆好抽屉后回报它的精确位置尺寸
pub fn set_side_rect(x: i32, y: i32, w: i32, hgt: i32) {
    SR_X.store(x, AO::Relaxed);
    SR_Y.store(y, AO::Relaxed);
    SR_W.store(w, AO::Relaxed);
    SR_H.store(hgt, AO::Relaxed);
}

/// 抽屉收起时清掉，避免残留矩形继续吃点击
pub fn clear_side_rect() {
    SR_W.store(0, AO::Relaxed);
    SR_H.store(0, AO::Relaxed);
}

fn cursor_in(hwnd: isize, p: POINT) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        GetWindowRect(h(hwnd), &mut r) != 0
            && p.x >= r.left
            && p.x < r.right
            && p.y >= r.top
            && p.y < r.bottom
    }
}

unsafe extern "system" fn wheel_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, MSLLHOOKSTRUCT};
    if code >= 0 {
        unsafe {
            let info = lparam as *const MSLLHOOKSTRUCT;
            let p = (*info).pt;
            let in_side = point_in_side(p);
            if wparam == 0x020A {
                let bar = HOOK_BAR.load(std::sync::atomic::Ordering::Relaxed);
                let video = HOOK_VIDEO.load(std::sync::atomic::Ordering::Relaxed);
                // 滚轮压在画面任何地方都算调音量（以前只认控制条，光标在画面上滚
                // 全靠网页里的 JS 上报，网页一换流/重载就收不到了，表现为"滚轮没反应、
                // 音量条不弹"）。抽屉上滚仍然走翻列表，由主循环按坐标分开处理。
                if cursor_in(bar, p) || in_side || cursor_in(video, p) {
                    let delta = ((*info).mouseData >> 16) as i16;
                    HOOK_STEPS.fetch_add(
                        if delta > 0 { 1 } else { -1 },
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    return 1;
                }
            } else if wparam == 0x0201 {
                if in_side {
                    // 左键按下落在抽屉上：记下来交给主循环换算成面板内坐标
                    SIDE_X.store(p.x, std::sync::atomic::Ordering::Relaxed);
                    SIDE_Y.store(p.y, std::sync::atomic::Ordering::Relaxed);
                    SIDE_CLICK.store(true, std::sync::atomic::Ordering::Relaxed);
                } else {
                    let bar = HOOK_BAR.load(std::sync::atomic::Ordering::Relaxed);
                    let video = HOOK_VIDEO.load(std::sync::atomic::Ordering::Relaxed);
                    if cursor_in(video, p) && !cursor_in(bar, p) {
                        VIDEO_CLICK.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            } else if wparam == 0x0202 {
                // 画面区域不再支持拖动窗口（长按左键拖窗误触太多，已取消）
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// 取走抽屉里的一次左键点击（屏幕坐标）
pub fn take_side_click() -> Option<(i32, i32)> {
    if SIDE_CLICK.swap(false, std::sync::atomic::Ordering::Relaxed) {
        Some((
            SIDE_X.load(std::sync::atomic::Ordering::Relaxed),
            SIDE_Y.load(std::sync::atomic::Ordering::Relaxed),
        ))
    } else {
        None
    }
}

/// 登记视频窗口，钩子据此判断「点在画面上」
pub fn set_video_window(hwnd: isize) {
    HOOK_VIDEO.store(hwnd, std::sync::atomic::Ordering::Relaxed);
}

// ---- 键盘钩子：搜索框打字用。
// 抽屉窗口拿不到键盘焦点（它是 WS_EX_NOACTIVATE 类的不抢焦点分层窗口，
// 而一旦让它抢焦点就会把网页的输入也抢掉），所以装一个低级键盘钩子，
// 只有搜索框处于输入状态时才把按键截下来自己用，其余时候原样放行。
#[derive(Clone, Copy, Debug)]
pub enum KbKey {
    Char(char),
    Back,
    Esc,
    Enter,
}

static KB_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static KB_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static KB_Q: std::sync::Mutex<Vec<KbKey>> = std::sync::Mutex::new(Vec::new());
static HOOK_KB: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// 抽屉打开时整体开钩子；搜索框是否在输入状态单独控制
pub fn set_key_capture(on: bool) {
    KB_ON.store(on, AO::Relaxed);
    if !on {
        KB_FOCUS.store(false, AO::Relaxed);
        ime_edit_focus(false);
        if let Ok(mut g) = KB_Q.lock() {
            g.clear();
        }
    }
}

/// 搜索框是否正在输入：是就把按键全部吃掉，否则只顺手抓 Esc
pub fn set_key_focus(on: bool) {
    KB_FOCUS.store(on, AO::Relaxed);
    if !on {
        ime_edit_focus(false);
        if let Ok(mut g) = KB_Q.lock() {
            g.retain(|k| matches!(k, KbKey::Esc));
        }
    }
}

pub fn take_keys() -> Vec<KbKey> {
    match KB_Q.lock() {
        Ok(mut g) => std::mem::take(&mut *g),
        Err(_) => Vec::new(),
    }
}

unsafe extern "system" fn kb_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT};
    // windows-sys 这版没开 KeyboardAndMouse feature，直接声明需要的三个函数
    #[link(name = "user32")]
    unsafe extern "system" {
        fn ToUnicodeEx(
            vk: u32,
            sc: u32,
            state: *const u8,
            buf: *mut u16,
            cch: i32,
            flags: u32,
            layout: isize,
        ) -> i32;
        fn GetKeyboardState(state: *mut u8) -> i32;
        fn MapVirtualKeyW(code: u32, map: u32) -> u32;
        fn GetKeyboardLayout(thread: u32) -> isize;
    }
    const MAPVK_VK_TO_VSC: u32 = 0;
    if code >= 0 && KB_ON.load(AO::Relaxed) {
        unsafe {
            let down = wparam == 0x0100 || wparam == 0x0104; // WM_KEYDOWN / WM_SYSKEYDOWN
            if down {
                let info = lparam as *const KBDLLHOOKSTRUCT;
                let vk = (*info).vkCode;
                // 输入法真的接上了 EDIT：字由控件收（WM_CHAR 出来的是汉字），
                // 这里只顺手截 Esc / Enter 交给主循环；拼字中（候选窗开着）连这两个都放行，
                // 否则「回车选词」会被我们当成切台吞掉。
                if KB_FOCUS.load(AO::Relaxed) && KB_IME.load(AO::Relaxed) {
                    let composing = ime_composing();
                    let k = match vk {
                        0x1B => Some(KbKey::Esc),
                        0x0D => Some(KbKey::Enter),
                        _ => None,
                    };
                    if let Some(k) = k {
                        if !composing {
                            if let Ok(mut g) = KB_Q.lock() {
                                g.push(k);
                            }
                            return 1;
                        }
                    }
                    return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
                }
                let key = match vk {
                    0x1B => Some(KbKey::Esc),
                    0x08 => Some(KbKey::Back),
                    0x0D => Some(KbKey::Enter),
                    _ => {
                        let mut state = [0u8; 256];
                        GetKeyboardState(state.as_mut_ptr());
                        let mut buf = [0u16; 8];
                        let sc = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
                        let n = ToUnicodeEx(
                            vk,
                            sc,
                            state.as_ptr(),
                            buf.as_mut_ptr(),
                            8,
                            0,
                            GetKeyboardLayout(0),
                        );
                        if n > 0 {
                            char::from_u32(buf[0] as u32)
                                .filter(|c| !c.is_control())
                                .map(KbKey::Char)
                        } else {
                            None
                        }
                    }
                };
                if let Some(k) = key {
                    if KB_FOCUS.load(AO::Relaxed) || matches!(k, KbKey::Esc) {
                        if let Ok(mut g) = KB_Q.lock() {
                            g.push(k);
                        }
                    }
                }
                // 搜索框激活时把按键全部吃掉，别让它们漏到网页上触发快捷键；
                // 没在输入时（只抓 Esc）照常放行
                if KB_FOCUS.load(AO::Relaxed) {
                    return 1;
                }
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// 装键盘钩子（搜索框打字）
pub fn install_keyboard_hook() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_KEYBOARD_LL};
    let h = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), std::ptr::null_mut(), 0) };
    HOOK_KB.store(h as isize, AO::Relaxed);
}

/// 画面区域是否刚被点过（取走即清）
pub fn take_video_click() -> bool {
    VIDEO_CLICK.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// 装上控制条专用的滚轮钩子
pub fn install_wheel_hook(bar_hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_MOUSE_LL};
    HOOK_BAR.store(bar_hwnd, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        SetWindowsHookExW(WH_MOUSE_LL, Some(wheel_proc), std::ptr::null_mut(), 0);
    }
}

/// 取走累计的滚轮步数
pub fn take_wheel_steps() -> i32 {
    HOOK_STEPS.swap(0, std::sync::atomic::Ordering::Relaxed)
}

/// 去掉 Win11 给窗口画的那一圈 1px DWM 描边。
/// 无边框窗口上它也照画，落在分层窗口上就是沿画布边一条细细的"方框"，
/// 黑底画面下最显眼。`DWMWA_BORDER_COLOR` 设成 `DWMWA_COLOR_NONE` 就彻底不画了。
pub fn kill_border(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
        DwmSetWindowAttribute(
            h(hwnd),
            34, // DWMWA_BORDER_COLOR
            &none as *const u32 as *const core::ffi::c_void,
            4,
        );
        // 顺带把标题栏/边框颜色也压掉，避免某些主题下再冒出一条亮边
        let cap: u32 = 0xFFFF_FFFE;
        DwmSetWindowAttribute(
            h(hwnd),
            35, // DWMWA_CAPTION_COLOR
            &cap as *const u32 as *const core::ffi::c_void,
            4,
        );
        // 让系统按新属性重算一次窗口框架，否则边框可能还留着上一次的缓存
        SetWindowPos(
            h(hwnd),
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Win11 圆角（实测无边框 + WebView2 下不生效，保留备用）
#[allow(dead_code)]
pub fn round_corners(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let pref: i32 = 2; // DWMWCP_ROUND
        DwmSetWindowAttribute(
            h(hwnd),
            33, // DWMWA_WINDOW_CORNER_PREFERENCE
            &pref as *const i32 as *const core::ffi::c_void,
            4,
        );
    }
}


/// 让客户区铺满整个窗口矩形。
/// 无边框窗口在 Win11 上仍然带一圈不可见的 DWM 拉伸边框（约 12px），
/// WebView2 只铺到客户区，于是画面四周露出一圈窗口底色——用户看到的就是「白边 / 黑边」。
/// 拦 WM_NCCALCSIZE 直接告诉系统「客户区就是整窗」，画面才真正贴边，
/// 配合 SetWindowRgn 的圆角也才能正好切在画面边缘上。
pub fn fit_client(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        SetWindowSubclass(h(hwnd), Some(nccalc_proc), 0x5954, 0);
        SetWindowPos(
            h(hwnd),
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

unsafe extern "system" fn nccalc_proc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    const WM_NCCALCSIZE: u32 = 0x0083;
    if msg == WM_NCCALCSIZE && wparam != 0 {
        // 返回 0 且不改 NCCALCSIZE_PARAMS：客户区 = 整个窗口
        return 0;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// 锁定窗口宽高比（拖动边框缩放时按视频比例走，画面不留黑边）。
/// tao 不暴露 WndProc，所以用 SetWindowSubclass 挂一个子类过程拦 WM_SIZING。
pub fn lock_aspect(hwnd: isize, ratio: f64) {
    if hwnd == 0 || ratio <= 0.1 {
        return;
    }
    RATIO_BITS.store(ratio.to_bits(), AO::Relaxed);
    unsafe {
        SetWindowSubclass(h(hwnd), Some(aspect_proc), 0x5953, 0);
    }
}

static RATIO_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(
        hwnd: HWND,
        proc_: Option<
            unsafe extern "system" fn(HWND, u32, usize, isize, usize, usize) -> isize,
        >,
        id: usize,
        data: usize,
    ) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
}

unsafe extern "system" fn aspect_proc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    const WM_SIZING: u32 = 0x0214;
    if msg == WM_SIZING && lparam != 0 {
        let bits = RATIO_BITS.load(AO::Relaxed);
        if bits != 0 {
            let ratio = f64::from_bits(bits);
            let r = unsafe { &mut *(lparam as *mut windows_sys::Win32::Foundation::RECT) };
            let w = (r.right - r.left).max(1);
            let hh = (r.bottom - r.top).max(1);
            let edge = wparam as u32;
            // 拖上下边就按高度定宽度，其余按宽度定高度
            if edge == 3 || edge == 6 {
                let want_w = (hh as f64 * ratio) as i32;
                r.right = r.left + want_w.max(160);
            } else {
                let want_h = (w as f64 / ratio) as i32;
                r.bottom = r.top + want_h.max(90);
            }
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// 真圆角：直接给窗口设一个圆角 region（DWM 那套在 WS_POPUP + 子窗口 WebView2 下
/// 实测四角仍然是直角，只能自己裁）。radius 用物理像素。
pub fn round_window(hwnd: isize, radius: i32) {
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    if hwnd == 0 {
        return;
    }
    unsafe {
        // radius <= 0 表示恢复直角（全屏时用），传 NULL region 让系统取消裁剪
        if radius <= 0 {
            SetWindowRgn(h(hwnd), std::ptr::null_mut(), 1);
            return;
        }
        let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        if GetWindowRect(h(hwnd), &mut r) == 0 {
            return;
        }
        let w = r.right - r.left;
        let hh = r.bottom - r.top;
        if w <= 0 || hh <= 0 {
            return;
        }
        // +1 免得最右边/最下边那一列被 region 切掉，r*2 是圆角的宽高
        let rgn = CreateRoundRectRgn(0, 0, w + 1, hh + 1, radius * 2, radius * 2);
        if rgn.is_null() {
            return;
        }
        // region 交给系统托管，不要自己 DeleteObject
        SetWindowRgn(h(hwnd), rgn, 1);
    }
}

/// 给内嵌 WebView2 子窗口设同样的圆角 region。
/// 只裁父窗口时，DWM 合成出来的网页画面四角仍然是尖的（子窗口画面会顶到角上），
/// 所以子窗口也得自己裁一刀，两边半径一致才看得出是圆角。
pub fn round_child(parent: isize, radius: i32) {
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClientRect};
    if parent == 0 {
        return;
    }
    unsafe {
        let mut pr: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        if GetClientRect(h(parent), &mut pr) == 0 {
            return;
        }
        TARGET_W.store(pr.right, AO::Relaxed);
        TARGET_H.store(pr.bottom, AO::Relaxed);
        let mut found: isize = 0;
        EnumChildWindows(
            h(parent),
            Some(find_webview_proc),
            &mut found as *mut isize as isize,
        );
        if found == 0 {
            return;
        }
        // radius <= 0 = 全屏，要直角铺满：必须把子窗口上的 region 清掉。
        // 留着旧 region 的话，全屏后窗口变大了，网页画面仍被裁在原来那个小矩形里，
        // 右边和下边就是一大片窗口底色（看着像"全屏没全屏"）。
        if radius <= 0 {
            SetWindowRgn(h(found), std::ptr::null_mut(), 1);
            return;
        }
        let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        if GetClientRect(h(found), &mut r) == 0 {
            return;
        }
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        let rgn = CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, radius * 2, radius * 2);
        if rgn.is_null() {
            return;
        }
        SetWindowRgn(h(found), rgn, 1);
    }
}

/// 网页子窗口：尺寸和家长客户区一样大的那个（WebView2 的 WRY_WEBVIEW）
static TARGET_W: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static TARGET_H: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

unsafe extern "system" fn find_webview_proc(child: HWND, lparam: isize) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let slot = unsafe { &mut *(lparam as *mut isize) };
    let mut r: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(child, &mut r) } != 0 {
        let w = TARGET_W.load(AO::Relaxed);
        let hh = TARGET_H.load(AO::Relaxed);
        if w > 0 && (r.right - w).abs() <= 2 && (r.bottom - hh).abs() <= 2 {
            *slot = child as isize;
            return 0;
        }
    }
    1
}

/// 控制条窗口：分层（逐像素透明）+ 不进任务栏
pub fn make_bar_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(h(hwnd), GWL_EXSTYLE);
        // WS_EX_NOACTIVATE：点击浮层（控制条 / 抽屉 / 提示条）不要让它们抢走激活焦点。
        // 抽屉里的隐形 EDIT 是输入法宿主，一旦抽屉被点成前台窗口，焦点就从 EDIT 上掉下来，
        // 输入法的组字串和候选窗会跑到别处 —— 用户看到的就是"框里一片空白、候选浮在外面"。
        const WS_EX_NOACTIVATE: isize = 0x0800_0000;
        SetWindowLongPtrW(
            h(hwnd),
            GWL_EXSTYLE,
            ex | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        );
        // 去掉窗口样式里的边框/标题/可缩放位：Win11 见到这些位就会沿窗口外框画一条
        // 1px 的边框线，落在分层窗口上就是控制条外那一圈"方框"。
        let st = GetWindowLongPtrW(h(hwnd), -16 /*GWL_STYLE*/);
        let strip: isize = 0x00C0_0000 /*WS_BORDER|WS_DLGFRAME*/ | 0x0004_0000 /*WS_THICKFRAME*/ | 0x0008_0000 /*WS_SYSMENU*/;
        SetWindowLongPtrW(h(hwnd), -16 /*GWL_STYLE*/, st & !strip);
    }
}

/// 挂到视频窗口下面（从属窗口，始终浮在视频之上）
pub fn set_owner(overlay: isize, owner: isize) {
    if overlay == 0 || owner == 0 {
        return;
    }
    unsafe {
        SetWindowLongPtrW(h(overlay), GWLP_HWNDPARENT, owner as isize);
    }
}

/// 移动上层窗口（不改大小、不激活）
pub fn move_only(hwnd: isize, x: i32, y: i32) {
    unsafe {
        SetWindowPos(
            h(hwnd),
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 鼠标穿透：浮层只负责显示，点击/滚轮一律落到下面的网页上
pub fn make_click_through(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(h(hwnd), GWL_EXSTYLE);
        SetWindowLongPtrW(
            h(hwnd),
            GWL_EXSTYLE,
            ex | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
        );
    }
}

/// 把分层窗口的矩形设成指定位置和尺寸。/// UpdateLayeredWindow 自己也会 resize，但面板展开这种一次改高 600px 的情况
/// 首帧偶发不生效（窗口还停在旧矩形），所以先显式摆正再贴图。
pub fn place(hwnd: isize, x: i32, y: i32, w: i32, hgt: i32) {
    unsafe {
        SetWindowPos(
            h(hwnd),
            std::ptr::null_mut(),
            x,
            y,
            w.max(1),
            hgt.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
        );
    }
}

pub fn show(hwnd: isize, visible: bool) {
    unsafe {
        ShowWindow(
            h(hwnd),
            if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
        );
    }
}

/// 把已经显示的浮层提到同组窗口的最上面（不动位置、不激活、不改大小）。
/// 启动遮罩铺满整个客户区，必须显式把控制条/提示条再提上来。
pub fn raise(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        SetWindowPos(
            h(hwnd),
            std::ptr::null_mut(), // HWND_TOP
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn cursor_pos() -> (i32, i32) {
    unsafe {
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        (p.x, p.y)
    }
}

// ---- 搜索框的中文输入 ----
// 自绘界面没有输入法上下文：低级键盘钩子里的 ToUnicodeEx 只能出 ASCII，
// 打字要过输入法（拼音→候选→汉字）就必须给输入法一个「真控件」当宿主。
// 做法：在抽屉里挂一个 2×2 像素的 EDIT 子窗口贴住搜索框，看不见，
// 但焦点在它身上，输入法会把候选窗开在它旁边，组合完成的汉字也由它收下（WM_CHAR），
// 我们每拍把它的文字读回来当搜索关键字。
static IME_EDIT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// 输入法当前是否真的接在 EDIT 上（没接上就退回钩子自己收 ASCII）
static KB_IME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// 输入法正在拼、还没定下来的那串（拼音/组字串）。
/// 由我们挂到 EDIT 上的子类窗口过程从 WM_IME_COMPOSITION 里抓下来 ——
/// 微软拼音是 TSF 输入法，光在外面 ImmGetCompositionStringW 常常读不到，
/// 但控件本身一定会收到 WM_IME_COMPOSITION，所以在控件里截是唯一可靠的路子。
static COMP_STR: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// EDIT 原来的窗口过程
static OLD_EDIT_PROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        dwex: u32,
        cls: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        hgt: i32,
        parent: isize,
        menu: isize,
        inst: isize,
        param: *mut core::ffi::c_void,
    ) -> isize;
    fn SetFocus(hwnd: isize) -> isize;
    fn GetFocus() -> isize;
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetWindowTextW(hwnd: isize, buf: *mut u16, n: i32) -> i32;
    fn SetWindowTextW(hwnd: isize, s: *const u16) -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
}

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmGetContext(hwnd: isize) -> isize;
    fn ImmReleaseContext(hwnd: isize, himc: isize) -> i32;
    fn ImmGetCompositionStringW(himc: isize, index: u32, buf: *mut core::ffi::c_void, len: u32)
        -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CallWindowProcW(
        prev: isize,
        hwnd: isize,
        msg: u32,
        wp: usize,
        lp: isize,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize;
}

/// 从输入法上下文里读组字串（COMPSTR，读不到再退回读法串 COMPREADSTR）
fn ime_comp_from_imm(hwnd: isize) -> String {
    const GCS_COMPSTR: u32 = 0x0008;
    const GCS_COMPREADSTR: u32 = 0x0001;
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return String::new();
        }
        let mut out = String::new();
        for idx in [GCS_COMPSTR, GCS_COMPREADSTR] {
            let n = ImmGetCompositionStringW(himc, idx, std::ptr::null_mut(), 0);
            if n > 0 {
                let mut buf = vec![0u16; (n as usize) / 2 + 1];
                let got = ImmGetCompositionStringW(
                    himc,
                    idx,
                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                    n as u32,
                );
                let len = (got.max(0) as usize) / 2;
                out = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
                if !out.is_empty() {
                    break;
                }
            }
        }
        ImmReleaseContext(hwnd, himc);
        out
    }
}

fn set_comp(s: String) {
    if let Ok(mut g) = COMP_STR.lock() {
        *g = s;
    }
}

/// EDIT 的子类窗口过程：只为把 WM_IME_COMPOSITION 里的组字串捞出来
unsafe extern "system" fn edit_proc(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize {
    const WM_IME_STARTCOMPOSITION: u32 = 0x010A;
    const WM_IME_ENDCOMPOSITION: u32 = 0x010D;
    const WM_IME_COMPOSITION: u32 = 0x010F;
    const GCS_COMPSTR: u32 = 0x0008;
    const GCS_RESULTSTR: u32 = 0x0800;
    if msg == WM_IME_STARTCOMPOSITION {
        set_comp(String::new());
        ime_align(hwnd);
        crate::logln("输入法: 开始组字");
    } else if msg == WM_IME_ENDCOMPOSITION {
        set_comp(String::new());
        crate::logln("输入法: 结束组字");
    } else if msg == WM_IME_COMPOSITION {
        let bits = lp as u32;
        let mut s = String::new();
        if bits & GCS_COMPSTR != 0 {
            s = ime_comp_from_imm(hwnd);
        }
        if bits & GCS_RESULTSTR != 0 {
            s.clear();
        }
        crate::logln(&format!("输入法: 组字 bits={bits:#x} '{}'", s));
        set_comp(s);
    }
    let old = OLD_EDIT_PROC.load(AO::Relaxed);
    unsafe {
        if old != 0 {
            CallWindowProcW(old, hwnd, msg, wp, lp)
        } else {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

fn widestr(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 建那个当输入法宿主的 EDIT（挂到抽屉窗口上，2×2 物理像素，看不见）
pub fn ime_edit_create(parent: isize) {
    if IME_EDIT.load(AO::Relaxed) != 0 {
        return;
    }
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const ES_AUTOHSCROLL: u32 = 0x0080;
    let cls = widestr("EDIT");
    let empty = widestr("");
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let hw = CreateWindowExW(
            0,
            cls.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
            0,
            0,
            2,
            2,
            parent,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hw != 0 {
            // 挂子类窗口过程，接住输入法的组字消息
            let old = SetWindowLongPtrW(h(hw), -4 /*GWLP_WNDPROC*/, edit_proc as *const () as usize as isize);
            OLD_EDIT_PROC.store(old, AO::Relaxed);
            IME_EDIT.store(hw, AO::Relaxed);
        }
    }
}

/// 跟着搜索框走：输入法拿这个控件的矩形算「光标在哪一行」，候选窗才会贴着搜索框弹。
/// 控件本身是透明的（画布父窗口是分层窗口，子窗口本来也不会被画出来），
/// 但尺寸必须是搜索框真实大小 —— 给 2×2 的话输入法算不出光标位置，候选窗会飘到屏幕边上。
pub fn ime_edit_place(x: i32, y: i32, w: i32, ht: i32) {
    let hw = IME_EDIT.load(AO::Relaxed);
    if hw == 0 {
        return;
    }
    unsafe {
        SetWindowPos(
            h(hw),
            std::ptr::null_mut(),
            x,
            y,
            w.max(8),
            ht.max(8),
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        ime_align(hw);
    }
}

/// 告诉输入法「组字窗口 / 候选窗摆这儿」（屏幕坐标，取搜索框左侧文字起点）
fn ime_align(hw: isize) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CompForm {
        style: u32,
        x: i32,
        y: i32,
        area_l: i32,
        area_t: i32,
        area_r: i32,
        area_b: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CandForm {
        index: u32,
        style: u32,
        x: i32,
        y: i32,
        area_l: i32,
        area_t: i32,
        area_r: i32,
        area_b: i32,
    }
    const CFS_POINT: u32 = 0x0002;
    const CFS_CANDIDATEPOS: u32 = 0x0040;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(hwnd: isize, r: *mut [i32; 4]) -> i32;
    }
    #[link(name = "imm32")]
    unsafe extern "system" {
        fn ImmSetCompositionWindow(himc: isize, f: *const CompForm) -> i32;
        fn ImmSetCandidateWindow(himc: isize, f: *const CandForm) -> i32;
    }
    unsafe {
        let himc = ImmGetContext(hw);
        if himc == 0 {
            crate::logln("输入法: 拿不到输入法上下文，候选窗位置设不上");
            return;
        }
        let mut r = [0i32; 4];
        GetWindowRect(hw, &mut r);
        crate::logln(&format!(
            "输入法: 锚点 框=({},{})-({},{}) 组字=({},{}) 候选=({},{})",
            r[0],
            r[1],
            r[2],
            r[3],
            r[0] + 6,
            r[1] + 4,
            r[0] + 6,
            r[3] + 6
        ));
        let cf = CompForm {
            style: CFS_POINT,
            x: r[0] + 6,
            y: r[1] + 4,
            area_l: r[0],
            area_t: r[1],
            area_r: r[2],
            area_b: r[3],
        };
        ImmSetCompositionWindow(himc, &cf);
        // 候选窗贴着搜索框下沿弹（跟普通输入框一样）
        let base = CandForm {
            index: 0,
            style: CFS_CANDIDATEPOS,
            x: r[0] + 6,
            y: r[3] + 6,
            area_l: r[0],
            area_t: r[1],
            area_r: r[2],
            area_b: r[3],
        };
        for i in 0..4u32 {
            let mut f = base;
            f.index = i;
            ImmSetCandidateWindow(himc, &f);
        }
        ImmReleaseContext(hw, himc);
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowExW(parent: isize, after: isize, cls: *const u16, name: *const u16) -> isize;
}

/// 第三方输入法阴影窗相对候选窗的位移（量一次缓存，避免累加漂移）
static DECO_OFF: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

/// 把第三方输入法自己画的候选窗搬到搜索框下面。
/// 微信输入法等 TSF 输入法完全不理会 ImmSetCandidateWindow，对自绘窗口会
/// 自己把候选条摆到屏幕左上角；只能按窗口类名找到它再自己挪。
/// 只在组字过程中调用（每帧一次），找不到就什么都不做。
pub fn ime_park_candidates(x: i32, y: i32) {
    const CAND: &str = "WeType.NativeCandidate.Direct2D.v2";
    const DECO: &str = "WeType.NativeCandidate.Decoration.v2";
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(hwnd: isize, r: *mut [i32; 4]) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
    }
    unsafe {
        let c = widestr(CAND);
        let hw = FindWindowExW(0, 0, c.as_ptr(), std::ptr::null());
        if hw == 0 {
            return;
        }
        if IsWindowVisible(hw) == 0 {
            // 候选窗收起时清掉缓存的相对位置，下次组字重新量
            DECO_OFF.lock().map(|mut g| *g = None).ok();
            return;
        }
        let mut r = [0i32; 4];
        GetWindowRect(hw, &mut r);
        let (w, ht) = (r[2] - r[0], r[3] - r[1]);
        if w <= 0 || ht <= 0 {
            return;
        }
        if (r[0] - x).abs() <= 2 && (r[1] - y).abs() <= 2 {
            return;
        }
        // 阴影窗和候选窗的相对位移只在「还没被我们挪过」的时候量一次，
        // 之后一律用这个缓存值，避免每帧累加把它推到屏幕外面
        let d = widestr(DECO);
        let dh = FindWindowExW(0, 0, d.as_ptr(), std::ptr::null());
        let mut off: Option<(i32, i32)> = None;
        if dh != 0 {
            let mut dr = [0i32; 4];
            GetWindowRect(dh, &mut dr);
            let here = (dr[0] - r[0], dr[1] - r[1]);
            let mut g = DECO_OFF.lock().ok();
            match g.as_deref_mut() {
                Some(slot) => {
                    if slot.is_none() && here.0.abs() < 200 && here.1.abs() < 200 {
                        *slot = Some(here);
                    }
                    off = *slot;
                }
                None => {
                    if here.0.abs() < 200 && here.1.abs() < 200 {
                        off = Some(here);
                    }
                }
            }
        }
        SetWindowPos(
            h(hw),
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if dh != 0 {
            if let Some((ox, oy)) = off {
                SetWindowPos(
                    h(dh),
                    std::ptr::null_mut(),
                    x + ox,
                    y + oy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// 输入焦点交给 EDIT / 交回去
pub fn ime_edit_focus(on: bool) {
    let hw = IME_EDIT.load(AO::Relaxed);
    if hw == 0 {
        return;
    }
    unsafe {
        SetFocus(if on { hw } else { 0 });
    }
    KB_IME.store(on && ime_edit_has_focus(), AO::Relaxed);
}

pub fn ime_edit_has_focus() -> bool {
    let hw = IME_EDIT.load(AO::Relaxed);
    hw != 0 && unsafe { GetFocus() } == hw
}

/// 每拍核对一次：焦点还挂在 EDIT 上，就把钩子那边的 ASCII 兜底关掉
pub fn ime_edit_refresh() -> bool {
    let ok = ime_edit_has_focus();
    KB_IME.store(ok, AO::Relaxed);
    ok
}

pub fn ime_edit_text() -> String {
    let hw = IME_EDIT.load(AO::Relaxed);
    if hw == 0 {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hw, buf.as_mut_ptr(), 256) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

pub fn ime_edit_set_text(s: &str) {
    let hw = IME_EDIT.load(AO::Relaxed);
    if hw == 0 {
        return;
    }
    let w = widestr(s);
    unsafe {
        SetWindowTextW(hw, w.as_ptr());
        // 光标放到末尾（EM_SETSEL），不然接着打字会从开头插
        SendMessageW(hw, 0x00B1, s.chars().count(), s.chars().count() as isize);
    }
}

/// 输入法正在拼、还没确定的那串（拼音字母）：画到我们自己的搜索框里用
pub fn ime_composition() -> String {
    // 子类过程截到的优先（TSF 输入法只能这样拿到）
    if let Ok(g) = COMP_STR.lock() {
        if !g.is_empty() {
            return g.clone();
        }
    }
    let hw = IME_EDIT.load(AO::Relaxed);
    if hw == 0 {
        return String::new();
    }
    ime_comp_from_imm(hw)
}

/// 输入法是不是正在拼字（候选窗开着）：这时候回车是「选词」，不能拿来切台
fn ime_composing() -> bool {
    if let Ok(g) = COMP_STR.lock() {
        if !g.is_empty() {
            return true;
        }
    }
    let hw = IME_EDIT.load(AO::Relaxed);
    if hw == 0 {
        return false;
    }
    !ime_comp_from_imm(hw).is_empty()
}


