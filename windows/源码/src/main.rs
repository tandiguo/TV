#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! 央视频 TV —— 纯 Rust 桌面壳
//!
//! * 视频窗口：tao 原生窗口 + wry(WebView2) 内嵌 https://www.yangshipin.cn/tv/home
//! * 悬浮控制条：单个 tao 事件循环内的第二个窗口，逐像素分层透明，
//!   界面完全由 Rust 自己做软件光栅化绘制（圆角、抗锯齿图元 + GDI 文字），
//!   没有任何 HTML/CSS/JS 界面、没有 Electron/Tauri。

mod bar;
mod bridge;
mod canvas;
mod config;
mod cover;
mod icons;
mod osd;
mod sidebar;
mod web;
mod win;

use bar::Bar;
use bridge::{Cmd, PlayerState, Shared};
use config::Config;
use cover::Cover;
use osd::Osd;
use sidebar::{SideAct, Sidebar};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tao::dpi::PhysicalPosition;
use tao::event::{ElementState, Event, MouseButton, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder};
use tao::window::{Fullscreen, Window, WindowBuilder};
use wry::dpi::{PhysicalPosition as WryPos, PhysicalSize as WrySize, Position, Size};
use wry::{Rect as WryRect, WebView, WebViewBuilder};

static LOG: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn log_ring() -> &'static Mutex<Vec<String>> {
    LOG.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn logln(msg: &str) {
    {
        let mut g = log_ring().lock().unwrap();
        g.push(msg.to_string());
        if g.len() > 300 {
            g.remove(0);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(config::exe_dir().join("ystv.log"))
    {
        use std::io::Write;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        // 带毫秒，方便量启动、点击、切台各段的真实耗时
        let _ = writeln!(
            f,
            "[{}.{:03}] {msg}",
            now.as_secs(),
            now.subsec_millis()
        );
    }
    #[cfg(debug_assertions)]
    println!("{msg}");
}

fn hwnd_of(w: &Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// 台名归一化：去掉空白和横线/分隔符，统一大写
fn norm_ch(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_' | '·' | ':' | '：' | '|'))
        .flat_map(|c| c.to_uppercase())
        .collect()
}

/// 在站点上报的频道清单里找目标台的位置
fn site_idx(list: &[String], label: &str) -> Option<usize> {
    if list.is_empty() {
        return None;
    }
    // 站点里有多个没有台名的同名占位台（三个 "(限免)"），
    // 抽屉里写成 "(限免)#2" 表示取清单里第 2 个
    if let Some((base, nth)) = label.rsplit_once('#') {
        if let Ok(n) = nth.parse::<usize>() {
            let b = norm_ch(base);
            if !b.is_empty() && n > 0 {
                let mut seen = 0usize;
                for (i, s) in list.iter().enumerate() {
                    if norm_ch(s) == b {
                        seen += 1;
                        if seen == n {
                            return Some(i);
                        }
                    }
                }
                return None;
            }
        }
    }
    let t = norm_ch(label);
    if t.is_empty() {
        return None;
    }
    if let Some(i) = list.iter().position(|s| norm_ch(s) == t) {
        return Some(i);
    }
    if let Some(i) = list.iter().position(|s| norm_ch(s).starts_with(&t)) {
        return Some(i);
    }
    // 反向：站点名比我们的短（如站点叫 "CCTV5+"，我们写 "CCTV-5+ 赛事"）
    let mut best: Option<(usize, usize)> = None;
    for (i, s) in list.iter().enumerate() {
        let n = norm_ch(s);
        if !n.is_empty() && t.starts_with(&n) {
            let len = n.chars().count();
            if best.map_or(true, |(_, l)| len > l) {
                best = Some((i, len));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// 清晰度档位的完整写法：站点有时候只给「蓝光」/「超清」/「高清」，
/// 气泡里统一补成带分辨率的全名（蓝光 1080P / 超清 720P / 高清 540P）
fn quality_full(name: &str) -> String {
    let t = name.trim();
    let head = t.split_whitespace().next().unwrap_or(t);
    let has_num = t.chars().any(|c| c.is_ascii_digit());
    if has_num || head.is_empty() {
        return t.to_string();
    }
    let tail = match head {
        "蓝光" => "1080P",
        "超清" => "720P",
        "高清" => "540P",
        "标清" => "480P",
        "流畅" => "360P",
        _ => "",
    };
    if tail.is_empty() {
        t.to_string()
    } else {
        format!("{head} {tail}")
    }
}

struct App {
    video: Window,
    video_hwnd: isize,
    bar_win: Window,
    bar_hwnd: isize,
    web: WebView,
    bar: Bar,
    cfg: Config,
    shared: Arc<Shared>,
    pending: Arc<Mutex<Vec<i32>>>,
    idx: usize,
    cursor: (f32, f32),
    bar_pos: (i32, i32),
    dragging: Option<((i32, i32), (i32, i32))>,
    dirty: bool,
    quit: bool,
    restore_tries: u32,
    restore_next: Arc<std::sync::Mutex<Option<Instant>>>,
    restore_ok: Arc<std::sync::atomic::AtomicBool>,
    sig: (bool, bool, bool, String, String),
    /// 保留所有权：tao 窗口一旦 Drop 会把 HWND 一起销毁
    #[allow(dead_code)]
    osd_win: Window,
    osd_hwnd: isize,
    osd: Osd,
    osd_pos: (i32, i32),
    osd_painting: bool,
    /// 左侧频道抽屉（独立分层窗口，不使用时可整窗隐藏，不挡网页）
    #[allow(dead_code)]
    side_win: Window,
    side_hwnd: isize,
    side: Sidebar,
    side_pos: (i32, i32),
    side_painting: bool,
    /// 控制条当前是否被自动隐藏了
    bar_hidden: bool,
    last_cursor: (i32, i32),
    idle_since: Instant,
    /// 网页报上来的站点频道清单（顺序与站点一致，切台按索引点）
    site_list: Vec<String>,
    /// 上次给视频窗口设 region 时用的 (宽,高)，窗口尺寸没变就不重复设
    rgn_key: (i32, i32),
    /// 遮罩窗口自己的圆角 region 缓存键（尺寸+全屏态），和视频窗口各记各的
    cover_rgn_key: (i32, i32),
    /// 上次给 WebView2 子窗口设过的 (宽,高)，没变就不再做跨进程 set_bounds
    web_bounds: (u32, u32),
    /// 当前在站点频道清单里的下标（切台/上下换台时维护，用来做即时提示）
    site_cur: Option<usize>,
    /// 正在换台（等站点换流出图）：提示挂到出图为止，超时才换文案/撤掉
    switch_wait: Option<SwitchWait>,
    /// 切全屏后还剩几拍要强制重排（系统改外框是异步的，一次 relayout 拿到的是旧尺寸）
    fs_settle: u32,
    /// 我们认为现在正处在站点画中画里（跟着页面每 600ms 的上报校正）
    pip_was: bool,
    /// 进画中画后，页面确实回报过一次 pip=true（不然刚最小化那 0.6 秒会被误判成"已经结束"）
    pip_seen: bool,
    /// 进画中画的时刻
    pip_at: Instant,
    /// 进画中画之前是不是暂停状态（结束画中画时决定要不要续播）
    pip_paused: bool,
    /// 主窗口是不是被我们自己最小化了（最小化按钮 / 进画中画）
    minimized: bool,
    /// 抽屉最后一次有动作的时刻：闲着几秒就自动收起
    side_idle: Instant,
    /// 上次切全屏的时刻：400ms 内的重复触发当连点吞掉
    fs_at: Instant,
    /// 启动遮罩（盖住网页原始页面，出图后撤掉）
    #[allow(dead_code)]
    cover_win: Window,
    cover_hwnd: isize,
    cover: Cover,
    /// 遮罩上一帧重绘的时刻（转环每 ~110ms 才重画一次）
    cover_tick: Instant,
    /// 遮罩是不是因为"卡住缓冲"才拉起来的（决定恢复时的文案）
    cover_stall: bool,
    /// 提示气泡重绘节拍（带转圈时每 ~90ms 重画一次）
    /// 清晰度切换等待：按钮要等站点真的切完才换字
    quality_wait: Option<QualityWait>,
    /// 卡顿救场：上次确认在播的时刻
    stall_last_ok: Instant,
    /// 已经执行到第几级救场（0 = 正常）
    stall_stage: u8,
    /// 最近几次卡顿的时刻（90 秒内卡两次就建议降清晰度）
    stall_marks: Vec<Instant>,
    /// 这一轮卡顿里是否已经提示过"降低清晰度"
    stall_hinted: bool,
    /// 网页报「暂停」是从什么时候开始的：启动/换流时会短暂报 paused，
    /// 要连着停住一会儿才认为是"真的暂停"，否则气泡会闪一下「暂停中」
    paused_since: Option<Instant>,
    /// 常挂气泡和真实状态对不上是从什么时候开始的：连着 1.2 秒都对不上才改，
    /// 否则刚点完按钮那一拍就被"迟到的旧状态"顶掉，气泡一闪就没
    sticky_conflict_since: Option<Instant>,
    /// 上一次记日志的暂停/静音值（状态有变化才写一行，方便事后核对时间线）
    log_paused: bool,
    log_muted: bool,
}

/// 一次清晰度切换的等待状态
struct QualityWait {
    t0: Instant,
    /// 目标档位头（"蓝光 1080P" → "蓝光"）：按钮等站点分辨率真的变了再换字
    head: String,
    /// 目标档位全名（气泡文案用）
    full: String,
    /// 已经提示过"切换较慢"
    hinted: bool,
}

/// 一次换台的等待状态
struct SwitchWait {
    t0: Instant,
    /// 目标台名（站点写法），用来判断页面到底切没切过去
    target: String,
    /// 提示文案（出图后还要挂着多停几秒，用原文案收尾）
    text: String,
    /// 已经见过 readyState==0（网页确实重新换流过）
    emptied: bool,
    /// 已经提示过"换流较慢"
    hinted: bool,
}
impl App {
    /// 根据视频窗口位置尺寸重新摆放控制条
    fn relayout(&mut self) {
        let pos = self
            .video
            .outer_position()
            .unwrap_or(PhysicalPosition::new(0, 0));
        let size = self.video.inner_size();
        let scale = self.video.scale_factor() as f32;
        self.bar.set_scale(scale);

        let w = (size.width as i32).max(320);
        let h = bar::Bar::height_for(scale);
        // 画布只做「玻璃条 + 一圈阴影余量」那么宽，再在窗口里居中摆放。
        // 之前画布铺满整窗宽，玻璃条两侧那大段透明区会被看成一条“方框”，
        // 黑底画面下尤其明显。
        let pad = bar::Bar::shadow_pad(scale);
        let cw = ((bar::Bar::natural_w(scale) as i32) + pad * 2).min(w);
        self.bar.canvas.resize(cw, h);
        self.bar_pos = (
            pos.x + (w - cw) / 2,
            pos.y + size.height as i32 - h,
        );

        // 网页子窗口每次重排都对齐到客户区：WM_NCCALCSIZE 改过客户区之后不会再发 Resized，
        // 子窗口如果还留着旧尺寸，右边和下边就会露出一条窗口底色（看着就是黑边/白边）。
        // set_bounds 是一次跨进程调用（几毫秒起），尺寸没变就跳过，否则每次点按钮都要白付一次。
        let want_w = size.width.max(1);
        let want_h = size.height.max(1);
        if self.web_bounds != (want_w, want_h) {
            let _ = self.web.set_bounds(WryRect {
                position: Position::Physical(WryPos::new(0, 0)),
                size: Size::Physical(WrySize::new(want_w, want_h)),
            });
            self.web_bounds = (want_w, want_h);
        }

        // 频道抽屉：贴左边贴顶部，下沿停在控制条玻璃条上方（留出 8 逻辑像素，不再压到工具条）
        let s = scale.max(1.0);
        // 四个角做 R 角：DWM 那套在无边框 + WebView2 子窗口下不生效，直接给窗口设圆角 region。
        // 全屏时用 (-1,-1) 当标记，表示要恢复成直角，否则屏幕边上会缺一块。
        let fs = self.shared.state.lock().unwrap().fullscreen;
        let key = if fs {
            (-1, -1)
        } else {
            (size.width as i32, size.height as i32)
        };
        let rr = if fs {
            0
        } else {
            ((24.0 * s) as i32).max(8)
        };
        if self.rgn_key != key {
            win::round_window(self.video_hwnd, rr);
            // 网页画面是独立子窗口，自己不裁的话四角还是尖的
            win::round_child(self.video_hwnd, rr);
            self.rgn_key = key;
        }
        let m = (bar::MARGIN * s) as i32;
        let sw = (sidebar::SIDE_W * s) as i32;
        let bar_top_off = ((bar::MARGIN + bar::BAR_H + 8.0) * s) as i32;
        let sh = (size.height as i32 - bar_top_off - m).max((160.0 * s) as i32);
        self.side.set_scale(scale);
        self.side.canvas.resize(sw, sh);
        self.side_pos = (pos.x + m, pos.y + m);
        self.bar.side_open = self.side.open;
        if self.side.open {
            win::place(self.side_hwnd, self.side_pos.0, self.side_pos.1, sw, sh);
            // 把面板的精确矩形告诉鼠标钩子，它据此判断点击/滚轮是否落在抽屉里
            win::set_side_rect(self.side_pos.0, self.side_pos.1, sw, sh);
            // 输入法宿主贴住整个搜索框（EDIT 是抽屉的子窗口，坐标是父窗口客户区坐标）
            if let Some(sr) = self.side.search_rect {
                win::ime_edit_place(
                    sr.x as i32,
                    sr.y as i32,
                    sr.w as i32,
                    sr.h as i32,
                );
            }
        } else {
            win::clear_side_rect();
        }

        if self.osd_painting {
            self.layout_osd();
            win::place(
                self.osd_hwnd,
                self.osd_pos.0,
                self.osd_pos.1,
                self.osd.canvas.w,
                self.osd.canvas.h,
            );
        }
        #[cfg(debug_assertions)]
        logln(&format!(
            "LAYOUT win=({},{}) size={}x{} canvas={}x{} bar_pos=({},{}) scale={}",
            pos.x, pos.y, size.width, size.height, w, h, self.bar_pos.0, self.bar_pos.1, scale
        ));
        self.dirty = true;
    }

    /// 音量提示浮层跟着窗口走：水平居中，落在控制条上方一点
    fn layout_osd(&mut self) {
        let pos = self
            .video
            .outer_position()
            .unwrap_or(PhysicalPosition::new(0, 0));
        let size = self.video.inner_size();
        let scale = self.video.scale_factor() as f32;
        self.osd.set_scale(scale);
        let w = self.osd.canvas.w;
        let h = self.osd.canvas.h;
        let x = pos.x + (size.width as i32 - w) / 2;
        let bar_h = self.bar.canvas.h.min(size.height as i32);
        let y = pos.y + size.height as i32 - bar_h - h + (4.0 * scale) as i32;
        // 窗口太矮时兜底往上挪，别跑出画面
        let y = y.max(pos.y + (16.0 * scale) as i32);
        self.osd_pos = (x, y);
    }

    fn paint_osd(&mut self) {
        if !self.osd.visible() {
            if self.osd_painting {
                win::show(self.osd_hwnd, false);
                self.osd_painting = false;
            }
            self.osd.hide();
            return;
        }
        self.layout_osd();
        self.osd.paint();
        win::place(
            self.osd_hwnd,
            self.osd_pos.0,
            self.osd_pos.1,
            self.osd.canvas.w,
            self.osd.canvas.h,
        );
        self.osd
            .canvas
            .present(self.osd_hwnd, self.osd_pos.0, self.osd_pos.1);
        win::show(self.osd_hwnd, true);
        self.osd_painting = true;
        // 遮罩（启动/缓存中）会把整块画面盖住，提示条必须压在它上面
        if self.cover.visible {
            win::raise(self.osd_hwnd);
        }
    }

    fn paint(&mut self) {
        let st = self.shared.state.lock().unwrap().clone();
        self.bar.paint(&self.cfg, &st);
        win::place(
            self.bar_hwnd,
            self.bar_pos.0,
            self.bar_pos.1,
            self.bar.canvas.w,
            self.bar.canvas.h,
        );
        self.bar
            .canvas
            .present(self.bar_hwnd, self.bar_pos.0, self.bar_pos.1);

        // 左侧频道抽屉
        if self.side.open {
            // 先按站点索引算出「正在播的那一台是哪一行」，抽屉只认这一行高亮，
            // 不再自己拿台名前缀去猜（否则同台号的多条线路会一起点亮）
            self.side.cur_label = self
                .current_pos()
                .and_then(|i| self.cfg.flat_channels().get(i).map(|c| c.label.clone()));
            let t0 = Instant::now();
            self.side.paint(&self.cfg, &st);
            let t1 = Instant::now();
            // 输入法宿主贴着搜索框（它的坐标刚在 paint 里算出来）
            if let Some(sr) = self.side.search_rect {
                win::ime_edit_place(
                    sr.x as i32,
                    sr.y as i32,
                    sr.w as i32,
                    sr.h as i32,
                );
            }
            win::place(
                self.side_hwnd,
                self.side_pos.0,
                self.side_pos.1,
                self.side.canvas.w,
                self.side.canvas.h,
            );
            let t2 = Instant::now();
            self.side
                .canvas
                .present(self.side_hwnd, self.side_pos.0, self.side_pos.1);
            let t3 = Instant::now();
            if t0.elapsed().as_millis() >= 8 {
                logln(&format!(
                    "抽屉重绘: 绘制{}ms 摆窗{}ms 提交{}ms",
                    (t1 - t0).as_millis(),
                    (t2 - t1).as_millis(),
                    (t3 - t2).as_millis()
                ));
            }
            if !self.side_painting {
                win::show(self.side_hwnd, true);
                self.side_painting = true;
            }
        } else if self.side_painting {
            win::show(self.side_hwnd, false);
            self.side_painting = false;
        }

        // 启动遮罩要跟着窗口走：拖动、缩放、全屏都要盖住新的客户区
        if self.cover.visible {
            self.paint_cover();
        }
    }

    fn state(&self) -> PlayerState {
        self.shared.state.lock().unwrap().clone()
    }

    /// 重新盖住网页（启动、换源重载网页时）
    fn show_cover(&mut self, why: &str) {
        // 把"出图了"的判据清零：换源重载后得等新页面重新报一次视频分辨率，
        // 否则上一台留下的 vid_w 还在，遮罩刚盖上去就被判成"已出图"立刻撤掉。
        {
            let mut st = self.shared.state.lock().unwrap();
            st.vid_w = 0;
            st.vid_h = 0;
        }
        self.shared.rs.store(0, Ordering::Relaxed);
        self.shared.playing.store(false, Ordering::Relaxed);
        self.cover.show();
        self.cover_stall = false;
        self.finish_cover_show(why);
    }

    /// 卡住时拉起「缓存中…」遮罩：画面其实已经冻住了，盖一层黑底
    /// 比让人盯着定格画面对劲，也顺带告诉人"系统在救"。
    fn show_cover_stall(&mut self) {
        self.cover.show_as(crate::cover::CoverKind::Buffering);
        self.cover_stall = true;
        self.finish_cover_show("卡顿缓冲");
    }

    /// 换台 / 切清晰度：画面中间转同一圈金环，环下面写一句进度文案。
    /// 不铺黑底，画质切换时画面还在放，只是多了一圈"在办"的提示。
    fn show_cover_switch(&mut self, text: &str) {
        self.cover.show_switch(text);
        self.cover_stall = false;
        self.finish_cover_show(text);
    }

    fn finish_cover_show(&mut self, why: &str) {
        self.cover_tick = Instant::now() - Duration::from_millis(500);
        self.paint_cover();
        logln(&format!("启动遮罩: 显示（{why}）hwnd={}", self.cover_hwnd));
    }

    fn hide_cover(&mut self, why: &str) {
        self.cover.hide();
        self.cover_stall = false;
        win::show(self.cover_hwnd, false);
        // 遮罩一撤，控制条重新提到最上（遮罩显示期间它被压在下面）
        win::raise(self.bar_hwnd);
        if self.osd_painting {
            win::raise(self.osd_hwnd);
        }
        logln(&format!(
            "启动遮罩: 撤除（{}，总耗时 {}ms）",
            why,
            self.cover.elapsed().as_millis()
        ));
    }

    /// 把遮罩画成「黑底 + 金色转环 + 加载中」，铺满整个客户区
    fn paint_cover(&mut self) {
        let pos = self
            .video
            .outer_position()
            .unwrap_or(PhysicalPosition::new(0, 0));
        let size = self.video.inner_size();
        let scale = self.video.scale_factor() as f32;
        let w = (size.width as i32).max(2);
        let h = (size.height as i32).max(2);
        if self.cover.canvas.w != w || self.cover.canvas.h != h {
            self.cover.canvas.resize(w, h);
        }
        self.cover.paint(scale);
        win::place(self.cover_hwnd, pos.x, pos.y, w, h);
        // 遮罩是独立的分层窗口，自己不裁四角就是直角 —— 首次启动那一整块黑底
        // 会在圆角的主窗口上顶出四个尖角。这里跟主窗口用同一套半径、同一个开关。
        let fs = self.shared.state.lock().unwrap().fullscreen;
        let s = scale.max(1.0);
        let rr = if fs { 0 } else { ((24.0 * s) as i32).max(8) };
        let key = if fs { (-1, -1) } else { (w, h) };
        if self.cover_rgn_key != key {
            win::round_window(self.cover_hwnd, rr);
            self.cover_rgn_key = key;
        }
        self.cover
            .canvas
            .present(self.cover_hwnd, pos.x, pos.y);
        win::show(self.cover_hwnd, true);
        // 控制条必须浮在遮罩上面，否则启动那几秒连按钮都看不见
        if !self.bar_hidden {
            win::raise(self.bar_hwnd);
        }
    }

    /// 画面下方飘一句提示，并且当场就画出来（不等下一拍）。
    /// 换台/换清晰度要等站点换流几百毫秒，先把"我收到了"摆到屏幕上，
    /// 手感上的那"慢一拍"大半就没了。
    fn toast(&mut self, text: &str) {
        self.osd.toast(text);
        self.paint_osd();
    }

    /// 换台提示：一直挂到画面真的出图（网页换流完成）才撤。
    /// 站点的换流本身要 0.6~2 秒，之前提示固定 1.2 秒就没了，画面还在黑着，
    /// 看着就像"点了没反应"。
    fn start_switch_hint(&mut self, text: &str, target: &str) {
        // 换台分两句：点下去先「正在换台 X」，出图后改成「已经换台 X」再挂 3 秒。
        // 中间那圈金环只转不写字（和启动时同一圈），字全交给底部气泡。
        // 在这里先挂成"很久"，出图/超时由 tick_switch 换文案或撤掉，
        // 免得站点换流 1~3 秒期间气泡自己先消失。
        self.osd.toast_hold(text, 15_000);
        self.paint_osd();
        self.show_cover_switch(text);
        self.switch_wait = Some(SwitchWait {
            t0: Instant::now(),
            target: target.to_string(),
            text: text.to_string(),
            emptied: false,
            hinted: false,
        });
    }

    /// 每拍检查换台是否已经出图
    fn tick_switch(&mut self) {
        let rs = self.shared.rs.load(Ordering::Relaxed);
        let playing = self.shared.playing.load(Ordering::Relaxed);
        let Some(w) = self.switch_wait.as_mut() else {
            return;
        };
        if rs < 2 {
            w.emptied = true;
        }
        let el = w.t0.elapsed();
        // 出图 = 见过"网页真的清空换流"(readyState<2 或 暂停) 之后又恢复播放。
        // 只看"在播"不行：站点点台后 DOM 立刻换高亮，旧的码流还在放，会立刻误判成功。
        // 万一 emptied 事件没收到（站点直接换 <video> 元素），2.5 秒后按在播兜底。
        let done = playing && (w.emptied || el > Duration::from_millis(2500));
        let slow = !w.hinted && el > Duration::from_millis(3000);
        let give_up = el > Duration::from_millis(9000);
        let ms = el.as_millis();
        let name = w.target.clone();
        let text = w.text.clone();
        if slow {
            w.hinted = true;
        }
        if done || give_up {
            self.switch_wait = None;
            self.hide_cover(if done { "换台出图" } else { "换台超时" });
            if done {
                // 出图之后提示别急着撤：把同一句改成「已切到 …」再挂两秒多，
                // 用户抬眼就能确认切成功了（原来出图即撤，眨眼就没了）
                logln(&format!("换台出图「{name}」: {ms}ms"));
                let tail = if text.contains("正在换台") {
                    text.replace("正在换台", "已经换台")
                } else {
                    text.replace("正在切换到", "已经换台 ")
                };
                self.osd.toast_hold(&tail, 3200);
                self.paint_osd();
                // 换台后**不**自动改清晰度：站点给哪档就播哪档。
                // 之前一出图就调 quality_set() 把档位补回上次选的（比如超清），
                // 站点随即再 emptied + loadstart 换一次流 —— 用户看到的就是
                // 「换台好了 → 又黑一下 → 才正常播」。按钮文字本来就会按
                // 600ms 状态上报里的真实分辨率自动校正，不需要这一手。
                if self.cfg.restore_quality {
                    self.apply_saved_quality();
                } else {
                    let now = self.state().quality;
                    if !now.is_empty() && !self.cfg.quality.is_empty() && now != self.cfg.quality {
                        logln(&format!(
                            "换台后保持站点档位「{now}」（不自动切回 {}）",
                            self.cfg.quality
                        ));
                    }
                }
            } else {
                logln(&format!("换台等待超时「{name}」: {ms}ms"));
                self.osd.toast_hold("换台较慢，已放弃等待", 2600);
                self.paint_osd();
            }
        } else if slow {
            // 慢的时候不另起气泡，直接把底部那句改一下（遮罩上不写字）
            self.osd
                .toast_hold(&format!("正在换台 {name}（有点慢）"), 15_000);
            self.paint_osd();
        }
    }

    /// 收起频道抽屉（按钮、Esc、空闲自动收起都走这里）
    fn close_side(&mut self, why: &str) {
        self.side.close();
        self.bar.side_open = false;
        win::set_key_capture(false);
        win::set_key_focus(false);
        win::clear_side_rect();
        win::show(self.side_hwnd, false);
        self.dirty = true;
        logln(&format!("频道抽屉: {why}"));
    }

    /// 最小化主窗口（「最小化」按钮和点「画中画」后都走这里）：
    /// 先把两个分层浮层藏掉，再最小化，否则浮层会孤零零留在桌面上。
    fn minimize_like_pip(&mut self) {
        if self.side.open {
            self.side.close();
            win::clear_side_rect();
            win::show(self.side_hwnd, false);
        }
        win::show(self.bar_hwnd, false);
        self.bar_hidden = true;
        self.osd_painting = false;
        win::show(self.osd_hwnd, false);
        self.osd.hide();
        self.video.set_minimized(true);
        self.minimized = true;
        logln("最小化主窗口");
    }

    /// 画中画结束（用户点小窗的「返回标签页」或 × 关掉，或者再点一次「画中画」）：
    /// 把主窗口恢复出来、接着播——不然留在任务栏里，用户会以为程序卡了。
    fn restore_from_pip(&mut self) {
        self.video.set_minimized(false);
        self.minimized = false;
        self.bar_hidden = false;
        self.relayout();
        self.paint();
        win::show(self.bar_hwnd, true);
        // 进画中画之前是在播的，回来就继续播；本来就暂停着的保持暂停
        if !self.pip_paused {
            web::eval(
                &self.web,
                "try{var v=document.querySelector('video');if(v&&v.paused)v.play()}catch(e){}",
            );
        }
        logln("画中画结束: 恢复主窗口");
    }

    /// 换台后把用户上次选的清晰度补回去（站点每次换流都回到默认档）
    fn apply_saved_quality(&mut self) {
        let want = self.cfg.quality.clone();
        if want.is_empty() {
            return;
        }
        let now = self.state().quality;
        if now == want {
            return;
        }
        let js = web::quality_set_js(&want);
        let t = want.clone();
        web::eval_cb(&self.web, &js, move |r| {
            logln(&format!("换台后恢复清晰度「{t}」: {r}"))
        });
    }

    fn show_bar(&mut self) {
        if self.bar_hidden {
            self.bar_hidden = false;
            // 先把分层表面画好提交，再显示窗口：否则 ShowWindow 之后到下一次 present 之间
            // 会先闪出一帧窗口默认白底（看着就像工具条下面多了一个白方块）
            self.paint();
            win::show(self.bar_hwnd, true);
            self.dirty = false;
            logln("控制条显示");
        }
        self.idle_since = Instant::now();
    }

    fn hide_bar(&mut self) {
        if !self.bar_hidden {
            self.bar_hidden = true;
            self.bar.clear_hover();
            win::show(self.bar_hwnd, false);
            logln("控制条自动收起");
        }
    }

    /// 每隔 200ms 跑一次：鼠标静止就把控制条收起来，动一下立刻回来；
    /// 顺带把到期的音量浮层关掉。
    fn tick_chrome(&mut self) {
        let now = Instant::now();
        let cur = win::cursor_pos();
        let moved = cur != self.last_cursor;
        self.last_cursor = cur;

        if !self.cfg.auto_hide {
            self.show_bar();
        } else {
            let p = self
                .video
                .outer_position()
                .unwrap_or(PhysicalPosition::new(0, 0));
            let s = self.video.inner_size();
            let over_video = cur.0 >= p.x
                && cur.0 < p.x + s.width as i32
                && cur.1 >= p.y
                && cur.1 < p.y + s.height as i32;
            if moved && over_video {
                self.show_bar();
            }
            let over_bar = cur.0 >= self.bar_pos.0
                && cur.0 < self.bar_pos.0 + self.bar.canvas.w
                && cur.1 >= self.bar_pos.1
                && cur.1 < self.bar_pos.1 + self.bar.canvas.h;
            if over_bar || self.side.open || self.dragging.is_some() {
                self.idle_since = now;
            } else if !self.bar_hidden
                && now.duration_since(self.idle_since) > Duration::from_millis(2200)
            {
                self.hide_bar();
            }
        }

        if !self.osd.visible() && self.osd_painting {
            self.paint_osd();
        }

        // 换台提示跟真实播放状态走；点过清晰度就把新档位记下来
        // 后台 JS 回调排进来的气泡（比如清晰度切到哪一档）
        let notice = self.shared.notice.lock().unwrap().take();
        if let Some(msg) = notice {
            if msg.starts_with("正在切换") {
                // 「正在切换清晰度 蓝光 1080P」这种：挂在底部气泡里，一直留到切完
                self.osd.toast_hold(&msg, 15_000);
                self.paint_osd();
            } else {
                // 站点播控条没找到之类：这次根本不会开始切，中间的圈要收掉
                if msg.contains("没找到") && self.quality_wait.is_none() {
                    self.hide_cover("清晰度未能开始");
                }
                self.toast(&msg);
            }
        }
        self.tick_quality();
        self.tick_switch();
        self.tick_sticky();
        if self.shared.quality_pick.swap(false, Ordering::Relaxed) {
            let q = self.state().quality;
            if !q.is_empty() && q != self.cfg.quality {
                self.cfg.quality = q.clone();
                self.cfg.save();
                logln(&format!("记住清晰度: {q}"));
            }
        }
    }

    /// 清晰度切换：等站点真的把码流换完（页面报上来的分辨率变了）才改按钮文字，
    /// 并且气泡先「正在切换到 X」、切完「已切换到 X」再挂几秒。
    fn tick_quality(&mut self) {
        // JS 回调刚落下的目标档位
        let target = self.shared.quality_target.lock().unwrap().take();
        if let Some((head, full)) = target {
            logln(&format!("清晰度: 等待站点切到「{full}」"));
            self.quality_wait = Some(QualityWait {
                t0: Instant::now(),
                head,
                full,
                hinted: false,
            });
        }
        let Some(qw) = self.quality_wait.as_ref() else {
            return;
        };
        let (head, full, el, hinted) = (qw.head.clone(), qw.full.clone(), qw.t0.elapsed(), qw.hinted);
        let now_q = self.state().quality;
        // 档位名一到就撤遮罩太早：站点这时刚 resize/seeking，readyState 还只有 1，
        // 撤了之后还要等 seeked/loadeddata 才真有画面，看着就是"撤完黑一下"。
        // 要求 readyState>=3（够一帧数据）且在播，才认为真的出图。
        let rs = self.shared.rs.load(Ordering::Relaxed);
        let playing = self.shared.playing.load(Ordering::Relaxed);
        let done = !now_q.is_empty() && now_q == head && rs >= 3 && playing;
        let slow = !hinted && el > Duration::from_millis(4000);
        let give_up = el > Duration::from_millis(10000);
        if done || give_up {
            self.quality_wait = None;
            self.hide_cover(if done { "清晰度已切换" } else { "清晰度超时" });
            if done {
                self.shared.state.lock().unwrap().quality = head.clone();
                self.shared.quality_pick.store(true, Ordering::Relaxed);
                self.osd.toast_hold(&format!("已经切换清晰度 {full}"), 3200);
                logln(&format!("清晰度已切换「{full}」: {}ms", el.as_millis()));
            } else {
                self.osd
                    .toast_hold(&format!("切换清晰度失败（当前 {}）", now_q), 3600);
                logln(&format!("清晰度切换超时「{full}」: {}ms", el.as_millis()));
            }
            self.paint_osd();
        } else if slow {
            if let Some(w) = self.quality_wait.as_mut() {
                w.hinted = true;
            }
            // 「码流有点慢」也只改底部那句，中间那圈继续单纯地转
            self.osd
                .toast_hold(&format!("正在切换清晰度 {full}（码流有点慢）"), 15_000);
            self.paint_osd();
        }
    }

    /// 常挂气泡：「暂停中」「静音中」跟着真实状态走。
    /// 状态一变就立刻纠正，状态没变就一直挂着；音量胶囊刚弹出来时先让它活完自己那几秒。
    fn tick_sticky(&mut self) {
        // 换台/清晰度这种正在进行的动作提示优先
        if self.switch_wait.is_some() || self.quality_wait.is_some() || self.cover.visible {
            return;
        }
        // 音量胶囊刚弹出来，等它自然消失再考虑常挂提示
        if let Some(t) = self.osd.shown_at {
            if t.elapsed() < Duration::from_millis(3000) {
                return;
            }
        }
        let st = self.state();
        // 状态变化写一行日志（核对气泡时间线用）
        if st.paused != self.log_paused || st.muted != self.log_muted {
            self.log_paused = st.paused;
            self.log_muted = st.muted;
            logln(&format!(
                "播放状态: 暂停={} 静音={}",
                st.paused, st.muted
            ));
        }
        // 启动/换流时页面会短暂报 paused，连着停住 0.7 秒才算"真的暂停"
        if !st.paused {
            self.paused_since = None;
        } else if self.paused_since.is_none() {
            self.paused_since = Some(Instant::now());
        }
        let steady_pause = self
            .paused_since
            .map(|t| t.elapsed() >= Duration::from_millis(700))
            .unwrap_or(false);
        let want = if steady_pause && st.paused {
            Some("暂停中".to_string())
        } else if st.muted {
            Some("静音中".to_string())
        } else {
            None
        };
        let cur = if self.osd.sticky {
            self.osd.toast.clone()
        } else {
            None
        };
        if want == cur {
            self.sticky_conflict_since = None;
            return;
        }
        // 不一致先记着，连续 1.2 秒都还矛盾才真正改气泡：
        // 否则刚点完按钮，下一拍赶上网页还没回报的旧状态，气泡就闪一下被撤掉
        match self.sticky_conflict_since {
            None => self.sticky_conflict_since = Some(Instant::now()),
            Some(t) if t.elapsed() >= Duration::from_millis(1200) => {
                self.sticky_conflict_since = None;
                match want {
                    Some(t) => {
                        self.osd.hold(&t);
                        self.paint_osd();
                    }
                    None => {
                        self.osd.hide();
                        self.paint_osd();
                    }
                }
            }
            _ => {}
        }
    }

    /// 卡顿救场：画面冻住就依次 ①弹「缓存中…」遮罩 ②重开当前台
    /// ③跳到缓冲末尾 ④重载网页；短时间内反复卡就提示降清晰度。
    fn tick_stall(&mut self) {
        let st = self.state();
        let playing = self.shared.playing.load(Ordering::Relaxed);
        let rs = self.shared.rs.load(Ordering::Relaxed);
        // 暂停、换台、画中画、最小化、启动遮罩期间都不算卡顿
        let exempt = st.paused
            || st.pip
            || self.minimized
            || self.switch_wait.is_some()
            || (self.cover.visible && !self.cover_stall)
            || self.quality_wait.is_some();
        if exempt {
            if self.stall_stage > 0 {
                self.stall_stage = 0;
            }
            self.stall_last_ok = Instant::now();
            return;
        }
        if playing && rs >= 2 {
            // 画面在走：收掉救场状态，遮罩如果是卡顿拉起来的就撤掉
            if self.stall_stage > 0 {
                let ms = self.stall_last_ok.elapsed().as_millis();
                self.stall_stage = 0;
                logln(&format!("卡顿恢复: 共 {}ms", ms));
                if self.cover_stall {
                    self.hide_cover("缓冲完成");
                    self.osd.toast_hold("缓冲完成，继续播放", 2600);
                    self.paint_osd();
                }
            }
            self.stall_last_ok = Instant::now();
            return;
        }
        let el = self.stall_last_ok.elapsed();
        // 刚起播/换流时 readyState 还是 0，不算卡
        if rs == 0 && el < Duration::from_millis(6000) {
            return;
        }
        if el >= Duration::from_millis(2500) && self.stall_stage == 0 {
            self.stall_stage = 1;
            self.stall_marks.push(Instant::now());
            // 只记最近 90 秒内的卡顿次数
            self.stall_marks
                .retain(|t| t.elapsed() <= Duration::from_secs(90));
            logln(&format!(
                "卡顿: 画面冻住 {}ms，显示「缓存中…」（90 秒内第 {} 次）",
                el.as_millis(),
                self.stall_marks.len()
            ));
            self.show_cover_stall();
            // 反复卡：多半是清晰度太高、带宽不够
            let q = self.state().quality;
            let high = q == "蓝光" || q == "超清" || q.is_empty();
            if self.stall_marks.len() >= 2 && !self.stall_hinted && high {
                self.stall_hinted = true;
                self.osd
                    .toast_hold("网络偏慢，建议点「清晰度」降低一档", 5000);
                self.paint_osd();
                logln("卡顿建议: 提示降低清晰度");
            }
        } else if el >= Duration::from_millis(6000) && self.stall_stage == 1 {
            self.stall_stage = 2;
            // 重开当前台（走站点自己的点台，等于让它重新拉流）
            let pos = self.current_pos();
            let list = self.site_list.clone();
            let raw = self.state().site_channel;
            let idx = site_idx(&list, &raw).or(pos);
            match idx {
                Some(i) => {
                    logln(&format!("卡顿救场: 重开当前台 #{i}"));
                    let js = web::click_channel_js(i);
                    web::eval_cb(&self.web, &js, |r| logln(&format!("卡顿重开台: {r}")));
                }
                None => logln("卡顿救场: 不知道当前是第几台，跳过重开"),
            }
        } else if el >= Duration::from_millis(12000) && self.stall_stage == 2 {
            self.stall_stage = 3;
            logln("卡顿救场: 跳到已缓冲末尾");
            web::eval_cb(&self.web, web::SEEK_LIVE, |r| {
                logln(&format!("卡顿追帧: {r}"))
            });
        } else if el >= Duration::from_millis(20000) && self.stall_stage == 3 {
            self.stall_stage = 4;
            logln("卡顿救场: 重载网页");
            web::eval(&self.web, "location.reload()");
            self.show_cover("卡死重载");
        }
    }

    /// 频道抽屉的鼠标交互。
    /// tao 不会给这个窗口投递鼠标事件（实测点击、移动都收不到），所以：
    /// 悬停交给每 200ms 的轮询，点击交给低级鼠标钩子记下的坐标，行为一样准。
    fn tick_side(&mut self) {
        if !self.side.open {
            return;
        }
        let (mx, my) = win::cursor_pos();
        let lx = (mx - self.side_pos.0) as f32;
        let ly = (my - self.side_pos.1) as f32;
        let inside = lx >= 0.0
            && ly >= 0.0
            && lx < self.side.canvas.w as f32
            && ly < self.side.canvas.h as f32;
        if inside {
            // 指针停在抽屉上就算"有人在用"，不动它几秒才自动收起
            self.side_idle = Instant::now();
            if self.side.on_move(lx, ly) {
                self.dirty = true;
            }
        } else if self.side.clear_hover() {
            self.dirty = true;
        }

        // 抽屉展开后一直没人动（指针也不在里面）就自己收起，别长时间挡着画面
        if !inside && self.side.open && self.side_idle.elapsed() > Duration::from_millis(4000)
        {
            self.close_side("空闲自动收起");
            return;
        }

        // 搜索框输入：输入法接在 EDIT 上时，字由控件自己收（汉字也能收），
        // 这里每拍把它的文字读回来当关键字；另外把「正在拼的拼音」也读出来画进框里，
        // 不然字都在隐形控件里，框里一片空白，看着就不像输入框。
        // 搜索框聚焦期间，只要焦点不在隐形 EDIT 上就重新抢回来：
        // 焦点一掉，输入法的组字/候选就挂到别的窗口上，框里看着还是空的。
        if self.side.focus && !win::ime_edit_has_focus() {
            win::ime_edit_focus(true);
        }
        if self.side.focus && win::ime_edit_refresh() {
            let t = win::ime_edit_text();
            let c = win::ime_composition();
            let mut need = false;
            if t != self.side.query {
                self.side_idle = Instant::now();
                self.side.set_query(&t);
                need = true;
            }
            if c != self.side.comp {
                self.side_idle = Instant::now();
                self.side.comp = c;
                need = true;
            }
            if need {
                self.relayout();
                self.dirty = false;
                self.paint();
            }
            // 组字过程中，把第三方输入法自己画的候选条拽到搜索框正下方
            if !self.side.comp.is_empty() {
                if let Some(sr) = self.side.search_rect {
                    let k = self.side.scale;
                    win::ime_park_candidates(
                        self.side_pos.0 + sr.x as i32,
                        self.side_pos.1 + sr.bottom() as i32 + (8.0 * k) as i32,
                    );
                }
            }
        }

        // 搜索框打字：低级键盘钩子攒下的按键在这里消化（输入法没接上时的兜底）
        let keys = win::take_keys();
        if !keys.is_empty() {
            self.side_idle = Instant::now();
            let mut paint = false;
            for k in keys {
                match k {
                    win::KbKey::Char(c) => {
                        if self.side.focus {
                            self.side.push_char(c);
                            paint = true;
                        }
                    }
                    win::KbKey::Back => {
                        if self.side.focus {
                            self.side.backspace();
                            paint = true;
                        }
                    }
                    win::KbKey::Enter => {
                        // 回车直接看第一个匹配结果
                        if let Some((label, _target)) = self.side.top_match(&self.cfg) {
                            logln(&format!("搜索回车切台: {label}"));
                            self.cmd(Cmd::Channel(label));
                            self.side.focus = false;
                            self.side.comp.clear();
                            win::set_key_capture(false);
                            paint = true;
                        }
                    }
                    win::KbKey::Esc => {
                        if self.side.focus {
                            self.side.focus = false;
                            self.side.comp.clear();
                            win::set_key_focus(false);
                        } else if !self.side.query.is_empty() {
                            self.side.query.clear();
                            self.side.scroll = 0;
                        } else {
                            self.side.close();
                            self.bar.side_open = false;
                            win::set_key_capture(false);
                            logln("频道抽屉: Esc 收起");
                        }
                        paint = true;
                    }
                }
            }
            if paint {
                self.relayout();
                self.dirty = false;
                self.paint();
            }
        }

        if let Some((x, y)) = win::take_side_click() {
            self.side_idle = Instant::now();
            let lx = (x - self.side_pos.0) as f32;
            let ly = (y - self.side_pos.1) as f32;
            // 窗口矩形可能比实际面板大一圈（拖动/缩放后的残留），落在面板外就当没点
            if lx < 0.0
                || ly < 0.0
                || lx >= self.side.canvas.w as f32
                || ly >= self.side.canvas.h as f32
            {
                return;
            }
            let hit = self.side.hit(lx, ly);
            logln(&format!(
                "抽屉点击 屏幕({x},{y}) 抽屉原点({},{}) 本地({lx:.0},{ly:.0}) -> {hit:?}",
                self.side_pos.0, self.side_pos.1
            ));
            // 除了点搜索框本身，任何一次点击都先退出输入状态
            self.side.focus = false;
            self.side.comp.clear();
            win::set_key_focus(false);
            match hit {
                Some(SideAct::Close) => {
                    self.side.close();
                    self.bar.side_open = false;
                    win::set_key_capture(false);
                    logln("频道抽屉: 收起");
                }
                Some(SideAct::Search) => {
                    self.side.focus = true;
                    win::set_key_focus(true);
                    win::set_key_capture(true);
                    // 焦点和已有文字同步给输入法宿主，汉字/拼音都由它收
                    win::ime_edit_set_text(&self.side.query);
                    win::ime_edit_focus(true);
                    logln(&format!(
                        "搜索框: 进入输入（输入法宿主 {}）",
                        if win::ime_edit_has_focus() {
                            "已接上"
                        } else {
                            "未接上，退回 ASCII"
                        }
                    ));
                }
                Some(SideAct::ClearSearch) => {
                    self.side.query.clear();
                    self.side.scroll = 0;
                    self.side.focus = true;
                    win::set_key_focus(true);
                    win::set_key_capture(true);
                    win::ime_edit_set_text("");
                    win::ime_edit_focus(true);
                }
                Some(SideAct::Tab(fav)) => {
                    self.side.set_tab(fav);
                    // 记住页签，下次打开抽屉还停在这一页
                    self.cfg.side_tab = self.side.tab;
                    self.cfg.save();
                    logln(if fav {
                        "抽屉页签: 收藏"
                    } else {
                        "抽屉页签: 频道"
                    });
                }
                Some(SideAct::Fav(label)) => {
                    let on = self.cfg.toggle_fav(&label);
                    self.cfg.save();
                    logln(&format!(
                        "收藏{}: {label}",
                        if on { "" } else { "取消" }
                    ));
                }
                Some(SideAct::Ch(name)) => self.cmd(Cmd::Channel(name)),
                None => {}
            }
            self.relayout();
            self.dirty = false;
            self.paint();
        }
    }

    fn cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::PlayPause => {
                // 先乐观翻转：页面回包要几百毫秒，等它上报再换图标，按下去就像没反应
                let paused = {
                    let mut st = self.shared.state.lock().unwrap();
                    st.paused = !st.paused;
                    st.paused
                };
                // 暂停：气泡常挂「暂停中」，一直挂着（状态一改主循环立刻纠偏）；
                // 播放：只提示几秒「播放中」就自己消失。
                if paused {
                    self.osd.hold("暂停中");
                } else {
                    self.osd.toast_hold("播放中", 3200);
                }
                self.paint_osd();
                web::eval_cb(&self.web, web::PLAY_PAUSE, |r| logln(&format!("播放切换: {r}")));
            }
            Cmd::Mute => {
                let muted = {
                    let mut st = self.shared.state.lock().unwrap();
                    st.muted = !st.muted;
                    st.muted
                };
                // 静音：常挂「静音中」；取消静音：提示几秒「已取消静音」
                if muted {
                    self.osd.hold("静音中");
                } else {
                    self.osd.toast_hold("已取消静音", 3200);
                }
                self.paint_osd();
                web::eval_cb(&self.web, web::MUTE, |r| logln(&format!("静音切换: {r}")));
            }
            Cmd::Prev => self.goto_neighbor(-1),
            Cmd::Next => self.goto_neighbor(1),
            Cmd::Channel(name) => {
                let channels = self.cfg.flat_channels();
                if let Some(pos) = channels.iter().position(|c| c.label == name) {
                    self.idx = pos;
                }
                let mut target = String::new();
                if let Some(p) = channels.iter().position(|c| c.label == name) {
                    target = channels[p].target.clone();
                }
                let list = self.site_list.clone();
                let label = name.clone();
                // 先按 target（站点原始写法，最准）找，找不到再按抽屉里显示的名字找
                let found = site_idx(&list, &target).or_else(|| site_idx(&list, &name));
                match found {
                    Some(i) => {
                        self.site_cur = Some(i);
                        let raw = list.get(i).cloned().unwrap_or_default();
                        self.start_switch_hint(&format!("正在换台 {name}"), &raw);
                        let js = web::click_channel_js(i);
                        let t0 = Instant::now();
                        web::eval_cb(&self.web, &js, move |r| {
                            logln(&format!(
                                "切换「{label}」#{i}(JS 往返 {}ms): {r}",
                                t0.elapsed().as_millis()
                            ))
                        });
                        self.bar.status = format!("正在切换到：{name}");
                    }
                    None => {
                        logln(&format!(
                            "切换「{label}」: 站点清单里没有（共 {} 个）",
                            list.len()
                        ));
                        self.bar.status = format!("{name}：站点没有这个频道");
                        self.toast(&format!("{name}：站点没有这个频道"));
                    }
                }
                self.shared.state.lock().unwrap().channel = name.clone();
            }
            Cmd::Quality => {
                logln("清晰度：切下一档");
                // 点上就在画面中间转起和启动时同一圈金环，按钮上的档位先不动：
                // 等站点真的把码流换完（页面回上来的 videoHeight 变了）再改字。
                self.osd.toast_hold("正在切换清晰度…", 15_000);
                self.paint_osd();
                self.show_cover_switch("正在切换清晰度…");
                let shared = self.shared.clone();
                web::eval_cb(&self.web, web::QUALITY_NEXT, move |r| {
                    // 回传是 JSON，字符串带引号，先剥掉
                    let r2 = r.trim_matches('"').to_string();
                    logln(&format!("清晰度切换: {r2}"));
                    let picked = r2
                        .strip_prefix("ok:")
                        .or_else(|| r2.strip_prefix("opening:"));
                    let mut msg = String::from("清晰度：站点播控条没找到");
                    if let Some(name) = picked {
                        // 按钮上只放档位头（"蓝光 1080P" → "蓝光"），气泡里给全名
                        let head = name.split_whitespace().next().unwrap_or(name);
                        if !head.is_empty() {
                            shared
                                .quality_target
                                .lock()
                                .unwrap()
                                .replace((head.to_string(), quality_full(name)));
                            msg = format!("正在切换清晰度 {}", quality_full(name));
                        }
                    }
                    *shared.notice.lock().unwrap() = Some(msg);
                });
                // 网页换码流要几百毫秒，之后 rely 600ms 的状态上报按实际分辨率校正按钮文字
            }
            Cmd::Reload => {
                web::eval(&self.web, "location.reload()");
                self.bar.status = "正在重新加载网页（换源）".into();
                logln("换源：重新加载网页");
                // 重载会把网页原始排版重新画一遍，遮罩立刻盖回去
                self.show_cover("换源重载");
            }
            Cmd::Home => {
                let u = serde_json::to_string(&self.cfg.url).unwrap_or_default();
                web::eval(&self.web, &format!("location.href={u}"));
                self.bar.status = "返回央视频首页".into();
                self.show_cover("返回首页");
            }
            Cmd::Pip => {
                // 以页面真实状态为准（不再用本地翻转量）：页面里已经有画中画元素 = 这次是退出
                let was_paused = self.shared.state.lock().unwrap().paused;
                let in_pip = self.shared.state.lock().unwrap().pip;
                web::eval_cb(&self.web, web::PIP, move |r| logln(&format!("画中画: {r}")));
                if in_pip {
                    logln("画中画: 退出");
                } else {
                    // 站点会在屏幕角落开一个独立的画中画小窗，主窗口留着只会是一片
                    // 「正在画中画模式下播放」的黑底，直接最小化，用任务栏点回来
                    self.pip_was = true;
                    self.pip_seen = false;
                    self.pip_at = Instant::now();
                    self.pip_paused = was_paused;
                    self.minimize_like_pip();
                }
            }
            Cmd::Fullscreen => {
                // 手快连点 / 双击会被当成两次切换，屏幕就在「全屏 ↔ 窗口」之间来回跳，
                // 400ms 内的第二次直接吞掉
                if self.fs_at.elapsed() < Duration::from_millis(400) {
                    logln("全屏: 连点忽略（400ms 内重复触发）");
                    return;
                }
                self.fs_at = Instant::now();
                let fs = {
                    let mut st = self.shared.state.lock().unwrap();
                    st.fullscreen = !st.fullscreen;
                    st.fullscreen
                };
                self.video.set_fullscreen(if fs {
                    Some(Fullscreen::Borderless(None))
                } else {
                    None
                });
                // 全屏改成等比（contain），否则 16:10 屏上 16:9 的画面会被横向拉伸
                web::eval(&self.web, &web::fs_js(fs));
                // 全屏是系统异步改外框：这一步立刻 relayout 拿到的还是旧尺寸，
                // 画面会停在原来的大小（右侧、下方露白）。接下来十几拍持续按真实尺寸重排，
                // 顺便把四角 region 重设成直角（全屏不要 R 角，要铺满屏幕）。
                self.rgn_key = (-9, -9);
                self.fs_settle = 24;
                logln(&format!("全屏: {fs}"));
                self.relayout();
            }
            Cmd::Minimize => self.minimize_like_pip(),
            Cmd::Close => {
                self.quit = true;
            }
            Cmd::Zoom(z) => {
                web::eval(&self.web, &format!("document.body.style.zoom='{z}'"));
                self.bar.status = format!("网页缩放 {:.0}%", z * 100.0);
            }
            Cmd::Volume(steps) => {
                let js = web::volume_js(steps);
                web::eval_cb(&self.web, &js, |r| logln(&format!("音量: {r}")));
                // 网页回报有延迟，先在本地按同样的步进算一个乐观值喂给浮层
                let (nv, muted) = {
                    let mut st = self.shared.state.lock().unwrap();
                    st.volume = (st.volume + steps as f32 * 0.05).clamp(0.0, 1.0);
                    (st.volume, st.muted)
                };
                self.osd.show(nv, muted);
                self.paint_osd();
                logln(&format!(
                    "音量浮层 {:.0}%{}",
                    nv * 100.0,
                    if muted { "（静音中）" } else { "" }
                ));
            }
            Cmd::Eval(js) => web::eval(&self.web, &js),
        }
        self.dirty = true;
    }

    /// 当前正在播的台在抽屉列表里的位置。
    /// 必须按「网页报上来的原始台名 → 站点索引 → 抽屉里同一个站点索引的那一条」来反查，
    /// 不能只看 self.idx：在网页侧栏直接点台、或者刚启动自动播的时候，self.idx 还是旧的。
    fn current_pos(&self) -> Option<usize> {
        let channels = self.cfg.flat_channels();
        if channels.is_empty() {
            return None;
        }
        let list = self.site_list.clone();
        let raw = self.state().site_channel.clone();
        let cur_label = self.state().channel.clone();
        // 优先用网页原文对齐站点索引
        if let Some(si) = site_idx(&list, &raw) {
            if let Some(p) = channels.iter().position(|c| {
                site_idx(&list, &c.target).or_else(|| site_idx(&list, &c.label)) == Some(si)
            }) {
                return Some(p);
            }
        }
        // 退路：按抽屉里显示的名字对
        if !cur_label.trim().is_empty() {
            if let Some(p) = channels.iter().position(|c| c.label == cur_label) {
                return Some(p);
            }
        }
        None
    }

    /// 上/下一个频道：严格按抽屉列表（也就是站点列表去掉 VIP 之后）的顺序走，
    /// 不再交给网页侧的 JS 自己数索引 —— 两边的清单结构一旦有出入就会跳错台。
    fn goto_neighbor(&mut self, dir: i32) {
        let channels = self.cfg.flat_channels();
        if channels.is_empty() {
            return;
        }
        let base = self.current_pos().unwrap_or(self.idx);
        let n = channels.len() as i32;
        let pos = (((base as i32 + dir) % n + n) % n) as usize;
        self.idx = pos;
        let c = channels[pos].clone();
        logln(&format!(
            "换台({}) 当前#{} → 目标#{}「{}」",
            if dir < 0 { "上一个" } else { "下一个" },
            base,
            pos,
            c.label
        ));
        self.goto_label(&c.label, &c.target);
    }

    /// 按抽屉里的台名切台（顺带起提示气泡、推进乐观索引）
    fn goto_label(&mut self, name: &str, target: &str) {
        let list = self.site_list.clone();
        let found = site_idx(&list, target).or_else(|| site_idx(&list, name));
        match found {
            Some(i) => {
                self.site_cur = Some(i);
                let raw = list.get(i).cloned().unwrap_or_default();
                self.start_switch_hint(&format!("正在换台 {name}"), &raw);
                let label = name.to_string();
                let js = web::click_channel_js(i);
                let t0 = Instant::now();
                web::eval_cb(&self.web, &js, move |r| {
                    logln(&format!(
                        "切换「{label}」#{i}(JS 往返 {}ms): {r}",
                        t0.elapsed().as_millis()
                    ))
                });
                self.bar.status = format!("正在切换到：{name}");
                self.shared.state.lock().unwrap().channel = name.to_string();
            }
            None => {
                logln(&format!(
                    "切换「{name}」: 站点清单里没有（共 {} 个）",
                    list.len()
                ));
                self.bar.status = format!("{name}：站点没有这个频道");
                self.toast(&format!("{name}：站点没有这个频道"));
            }
        }
    }

    fn step_channel(&mut self, dir: i32) {
        self.goto_neighbor(dir);
    }
}

fn main() {
    let t_app = Instant::now();
    logln("=== TV 启动 ===");
    // WebView2 默认会在窗口失焦/被遮挡时把渲染进程降频，切到别的程序再切回来
    // 就会觉得"点一下要等一下"。这几个开关关掉节流，顺带让后台的换台也跑满速。
    unsafe {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--disable-background-timer-throttling \
             --disable-renderer-backgrounding \
             --disable-backgrounding-occluded-windows \
             --disable-features=CalculateNativeWinOcclusion",
        );
    }
    let cfg = Config::load();
    let shared = Arc::new(Shared::new());
    let pending: Arc<Mutex<Vec<i32>>> = Arc::new(Mutex::new(Vec::new()));

    let event_loop: EventLoop<()> = EventLoopBuilder::<()>::with_user_event().build();

    let video = WindowBuilder::new()
        .with_title("TV")
        .with_inner_size(tao::dpi::LogicalSize::new(1366.0, 768.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(720.0, 420.0))
        .with_decorations(false)
        .with_resizable(true)
        .build(&event_loop)
        .expect("创建视频窗口失败");
    let video_hwnd = hwnd_of(&video);
    // Win11 会给窗口描一圈 1px 边框，落在分层窗口/圆角窗口上就是一条"方框"，直接关掉
    win::kill_border(video_hwnd);
    // 窗口宽高比锁成 16:9：拉边框缩放时按视频比例走，画面既不裁也不留黑边
    win::lock_aspect(video_hwnd, 16.0 / 9.0);
    // 客户区铺满整窗：去掉无边框窗口残留的 DWM 拉伸边框，画面才能真正贴到窗口边上
    win::fit_client(video_hwnd);

    // 上次关窗的位置尺寸；没有就按显示器工作区给个 16:9 居中（上移避开任务栏）
    let mut restored = false;
    if let Some(w) = cfg.win {
        if w[2] > 480 && w[3] > 320 {
            let inside = event_loop.primary_monitor().map_or(true, |m| {
                let ms = m.size();
                let mp = m.position();
                w[0] >= mp.x - 40
                    && w[1] >= mp.y - 40
                    && w[0] < mp.x + ms.width as i32 - 80
                    && w[1] < mp.y + ms.height as i32 - 80
            });
            if inside {
                // 旧配置里可能存着非 16:9 的尺寸，恢复时按视频比例纠一次，免得一启动就带边
                let want_h = ((w[2] as f32) / (16.0 / 9.0)).round() as i32;
                video.set_inner_size(tao::dpi::PhysicalSize::new(w[2], want_h));
                video.set_outer_position(PhysicalPosition::new(w[0], w[1]));
                restored = true;
                logln(&format!(
                    "恢复窗口位置 {}x{} @ {},{}（按 16:9 校正为 {}x{}）",
                    w[2], w[3], w[0], w[1], w[2], want_h
                ));
            }
        }
    }
    if !restored {
        video.set_inner_size(tao::dpi::LogicalSize::new(1240.0, 697.0));
        if let Some(m) = event_loop.primary_monitor() {
            let ms = m.size();
            let mp = m.position();
            let size = video.inner_size();
            let w = size.width as i32;
            let h = size.height as i32;
            let x = mp.x + ((ms.width as i32 - w) / 2).max(0);
            let y = mp.y + (((ms.height as i32 - h) / 2) - 60).max(0);
            video.set_outer_position(PhysicalPosition::new(x, y));
        }
    }

    // 启动遮罩窗口：必须在建 WebView2 之前就立起来并盖住客户区。
    // 网页在注入脚本生效之前会先按站点自己的排版画一遍（顶部导航 + 右侧频道栏 +
    // 底部节目单），不盖的话启动那几秒看到的就是"央视频网页"，不像个电视软件。
    let cover_win = WindowBuilder::new()
        .with_title("TV")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .build(&event_loop)
        .expect("创建启动遮罩窗口失败");
    let cover_hwnd = hwnd_of(&cover_win);
    win::make_bar_window(cover_hwnd);
    win::kill_border(cover_hwnd);
    win::set_owner(cover_hwnd, video_hwnd);
    // 只负责盖画面：点击/滚轮照样落到网页上，不抢焦点
    win::make_click_through(cover_hwnd);
    logln(&format!(
        "启动分段: 启动遮罩就绪 {}ms",
        t_app.elapsed().as_millis()
    ));

    let ipc_shared = shared.clone();
    let ipc_pending = pending.clone();
    let init_js = web::init_js();
    let webview = WebViewBuilder::new()
        .with_url(&cfg.url)
        .with_user_agent(web::UA)
        .with_background_color((0, 0, 0, 255))
        .with_initialization_script(&init_js)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let body = req.body().clone();
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                let t = v.get("t").and_then(|x| x.as_str()).unwrap_or("");
                if t == "log" {
                    logln(&format!("[page] {}", v.get("msg").and_then(|x| x.as_str()).unwrap_or("")));
                }
                if t == "dbl" {
                    ipc_shared.dbl_click.store(true, Ordering::Relaxed);
                }
                if t == "click" {
                    ipc_shared.click_wake.store(true, Ordering::Relaxed);
                }
                if t == "nav" {
                    let d = v.get("dir").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    if d != 0 {
                        if let Ok(mut g) = ipc_pending.lock() {
                            g.push(d);
                        }
                    }
                }
                if t == "vol" {
                    let d = v.get("dir").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    ipc_shared.vol_steps.fetch_add(d, Ordering::Relaxed);
                }
                if t == "ev" {
                    // 视频事件时间线（换台/切清晰度后「黑一下」就是靠这几行对时间的）
                    crate::logln(&format!(
                        "视频事件: {} rs={} t={}ms",
                        v.get("m").and_then(|x| x.as_str()).unwrap_or("-"),
                        v.get("rs").and_then(|x| x.as_i64()).unwrap_or(-1),
                        v.get("ms").and_then(|x| x.as_i64()).unwrap_or(0),
                    ));
                }
                if t == "diag" {
                    crate::logln(&format!(
                        "画面自检: vp={}x{} vid={}x{} rect=({},{}) {}x{}",
                        v.get("vw").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("vh").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("cw").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("ch").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("rx").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("ry").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("rw").and_then(|x| x.as_i64()).unwrap_or(0),
                        v.get("rh").and_then(|x| x.as_i64()).unwrap_or(0),
                    ));
                }
                if t == "chs" {
                    if let Some(arr) = v.get("list").and_then(|x| x.as_array()) {
                        let names: Vec<String> = arr
                            .iter()
                            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                            .filter(|s| !s.is_empty())
                            .collect();
                        if let Ok(mut g) = ipc_shared.site_list.lock() {
                            if *g != names {
                                *g = names;
                            }
                        }
                    }
                }
                if t == "state" {
                    let paused = v.get("paused").and_then(|x| x.as_bool()).unwrap_or(false);
                    let rs = v.get("rs").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    let ended = v.get("ended").and_then(|x| x.as_bool()).unwrap_or(false);
                    ipc_shared.rs.store(rs, Ordering::Relaxed);
                    ipc_shared
                        .playing
                        .store(!paused && rs >= 2 && !ended, Ordering::Relaxed);
                    let mut st = ipc_shared.state.lock().unwrap();
                    st.paused = paused;
                    st.muted = v.get("muted").and_then(|x| x.as_bool()).unwrap_or(false);
                    st.volume = v.get("vol").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
                    if let Some(t) = v.get("title").and_then(|x| x.as_str()) {
                        st.title = t.to_string();
                    }
                    if let Some(c) = v.get("ch").and_then(|x| x.as_str()) {
                        if !c.is_empty() {
                            st.site_channel = c.to_string();
                        }
                    }
                    // 清晰度档位：站点播控给的就用它，没给就按视频分辨率推一个
                    if let Some(q) = v.get("q").and_then(|x| x.as_str()) {
                        if !q.is_empty() {
                            st.quality = q.to_string();
                        }
                    }
                    // 站点自己的画中画状态（用户点小窗的「返回标签页」或 × 关掉，
                    // 这里会立刻变 false，主循环据此把主窗口恢复出来继续播）
                    st.pip = v.get("pip").and_then(|x| x.as_bool()).unwrap_or(false);
                    // 画面真出图了没有（videoWidth>0）：启动遮罩靠它撤掉
                    st.vid_w = v.get("vidw").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    st.vid_h = v.get("vidh").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    if let Some(d) = v.get("dbg").and_then(|x| x.as_str()) {
                        if !d.is_empty() && d != st.dbg {
                            logln(&format!("视频盒: {d}"));
                            st.dbg = d.to_string();
                        }
                    }
                }
            }
        })
        .build_as_child(&video)
        .expect("创建内嵌网页失败");
    logln(&format!(
        "启动分段: WebView2 内核创建完成 {}ms",
        t_app.elapsed().as_millis()
    ));

    let bar_win = WindowBuilder::new()
        .with_title("ystv-bar")
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size(tao::dpi::LogicalSize::new(900.0, 96.0))
        .with_visible(false)
        .build(&event_loop)
        .expect("创建控制条窗口失败");
    let bar_hwnd = hwnd_of(&bar_win);
    win::make_bar_window(bar_hwnd);
    win::kill_border(bar_hwnd);
    win::set_owner(bar_hwnd, video_hwnd);
    win::install_wheel_hook(bar_hwnd);
    win::set_video_window(video_hwnd);
    // 搜索框打字：抽屉窗口拿不到键盘焦点，只能自己装低级钩子抓按键
    win::install_keyboard_hook();

    // 音量提示浮层：也是分层窗口，鼠标完全穿透（不吃点击）
    let osd_win = WindowBuilder::new()
        .with_title("ystv-osd")
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size(tao::dpi::LogicalSize::new(280.0, 80.0))
        .with_visible(false)
        .build(&event_loop)
        .expect("创建音量浮层失败");
    let osd_hwnd = hwnd_of(&osd_win);
    win::make_bar_window(osd_hwnd);
    win::kill_border(osd_hwnd);
    win::set_owner(osd_hwnd, video_hwnd);
    win::make_click_through(osd_hwnd);

    // 左侧频道抽屉：分层窗口，但需要接收点击，所以不设鼠标穿透
    let side_win = WindowBuilder::new()
        .with_title("ystv-side")
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size(tao::dpi::LogicalSize::new(320.0, 620.0))
        .with_visible(false)
        .build(&event_loop)
        .expect("创建频道抽屉窗口失败");
    let side_hwnd = hwnd_of(&side_win);
    win::make_bar_window(side_hwnd);
    win::kill_border(side_hwnd);
    win::set_owner(side_hwnd, video_hwnd);
    // 搜索框的中文输入：给抽屉挂一个看不见的 EDIT 当输入法宿主
    win::ime_edit_create(side_hwnd);

    let scale = video.scale_factor() as f32;

    let mut app = App {
        video,
        video_hwnd,
        bar_win,
        bar_hwnd,
        web: webview,
        bar: Bar::new(scale),
        cfg: cfg.clone(),
        shared: shared.clone(),
        pending: pending.clone(),
        idx: 0,
        cursor: (0.0, 0.0),
        bar_pos: (0, 0),
        dragging: None,
        dirty: true,
        quit: false,
        restore_tries: 0,
        restore_next: Arc::new(std::sync::Mutex::new(None)),
        restore_ok: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        sig: (false, false, false, String::new(), String::new()),
        osd_win,
        osd_hwnd,
        osd: Osd::new(scale),
        osd_pos: (0, 0),
        osd_painting: false,
        side_win,
        side_hwnd,
        side: Sidebar::new(scale),
        side_pos: (0, 0),
        side_painting: false,
        bar_hidden: false,
        last_cursor: win::cursor_pos(),
        idle_since: Instant::now(),
        site_list: Vec::new(),
        rgn_key: (0, 0),
        cover_rgn_key: (0, 0),
        web_bounds: (0, 0),
        site_cur: None,
        switch_wait: None,
        fs_settle: 0,
        pip_was: false,
        pip_seen: false,
        pip_at: Instant::now(),
        pip_paused: false,
        minimized: false,
        side_idle: Instant::now(),
        fs_at: Instant::now() - Duration::from_secs(10),
        cover_win,
        cover_hwnd,
        cover: Cover::new(),
        cover_tick: Instant::now(),
        cover_stall: false,
        quality_wait: None,
        stall_last_ok: Instant::now(),
        stall_stage: 0,
        stall_marks: Vec::new(),
        stall_hinted: false,
        paused_since: None,
        sticky_conflict_since: None,
        log_paused: false,
        log_muted: false,
    };

    app.side.tab = cfg.side_tab.min(1);
    app.relayout();
    app.paint();
    win::show(app.bar_hwnd, true);
    // 遮罩最后显示：这样它在 z 序里本来就排在控制条下面，再 raise 一次控制条做兜底
    app.show_cover("启动");
    logln(&format!(
        "启动分段: 窗口+内核+首帧完成 {}ms",
        t_app.elapsed().as_millis()
    ));

    if cfg.start_fullscreen {
        app.video.set_fullscreen(Some(Fullscreen::Borderless(None)));
        app.shared.state.lock().unwrap().fullscreen = true;
        web::eval(&app.web, &web::fs_js(true));
        app.rgn_key = (-9, -9);
        app.fs_settle = 24;
        app.relayout();
    }
    if cfg.start_muted {
        web::eval(&app.web, "try{var v=document.querySelector('video');if(v)v.muted=true}catch(e){}");
    }
    // 纯净模式：把开关写进 localStorage，注入脚本会在每次导航后自动套用样式
    let clean_js = web::clean_css_js(cfg.clean);
    web::eval(&app.web, &clean_js);
    if (cfg.zoom - 1.0).abs() > 0.001 {
        web::eval(&app.web, &format!("document.body.style.zoom='{}'", cfg.zoom));
    }

    let video_id = app.video.id();
    let bar_id = app.bar_win.id();
    let side_id = app.side_win.id();

    event_loop.run(move |event, _elwt, control_flow| {
        // 40ms：抽屉的悬停/点击、控制条自动收起都靠这个节拍轮询，
        // 之前 200ms 会让点抽屉“慢一拍”，代价只是一秒 25 次取光标位置。
        // 抽屉是钩子 + 轮询驱动的，这一拍直接决定「点抽屉慢半拍」有多明显。
        // 16ms ≈ 一帧，开销只是一次 GetCursorPos + 命中测试，代价可忽略。
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16));

        match event {
            Event::WindowEvent { window_id, event, .. } if window_id == video_id => match event {
                WindowEvent::CloseRequested => {
                    app.quit = true;
                }
                WindowEvent::Resized(size) => {
                    let _ = app.web.set_bounds(WryRect {
                        position: Position::Physical(WryPos::new(0, 0)),
                        size: Size::Physical(WrySize::new(size.width.max(1), size.height.max(1))),
                    });
                    app.relayout();
                    if size.width > 0 && size.height > 0 && !app.bar_hidden {
                        win::show(app.bar_hwnd, true);
                    }
                }
                WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => app.relayout(),
                WindowEvent::Destroyed => app.quit = true,
                _ => {}
            },
            Event::WindowEvent { window_id, event, .. } if window_id == bar_id => match event {
                WindowEvent::CursorMoved { .. } => {
                    let (mx, my) = win::cursor_pos();
                    app.cursor = (
                        (mx - app.bar_pos.0) as f32,
                        (my - app.bar_pos.1) as f32,
                    );
                    if let Some((start_mouse, start_win)) = app.dragging {
                        let nx = start_win.0 + (mx - start_mouse.0);
                        let ny = start_win.1 + (my - start_mouse.1);
                        win::move_only(app.video_hwnd, nx, ny);
                        app.relayout();
                    } else if app.bar.on_move(app.cursor.0, app.cursor.1) {
                        app.dirty = true;
                    }
                }
                WindowEvent::CursorLeft { .. } => {
                    app.bar.clear_hover();
                    app.dirty = true;
                }
                WindowEvent::MouseInput { state, button, .. } if button == MouseButton::Left => {
                    if state == ElementState::Pressed {
                        let t_click = Instant::now();
                        // 直接读系统光标位置换算成控制条内部坐标，避免用到过期的鼠标位置
                        let (mx, my) = win::cursor_pos();
                        let lx = (mx - app.bar_pos.0) as f32;
                        let ly = (my - app.bar_pos.1) as f32;
                        app.cursor = (lx, ly);
                        logln(&format!(
                            "控制条点击: 屏幕=({mx},{my}) 条内=({lx:.0},{ly:.0}) 画布={}x{}",
                            app.bar.canvas.w, app.bar.canvas.h
                        ));
                        let out = app.bar.on_click(lx, ly, &mut app.cfg);
                        if out.save {
                            app.cfg.save();
                        }
                        if out.toggle_side {
                            app.side.toggle();
                            app.bar.side_open = app.side.open;
                            app.side_idle = Instant::now();
                            // 打开就定位到正在播的台：列表滚到那一行，眼睛不用自己找
                            if app.side.open && app.side.tab == 0 {
                                let st = app.state();
                                let want = if st.channel.trim().is_empty() {
                                    st.site_channel.clone()
                                } else {
                                    st.channel.clone()
                                };
                                let label = if st.channel.trim().is_empty() {
                                    app.cfg
                                        .flat_channels()
                                        .into_iter()
                                        .find(|c| c.target == want || c.label == want)
                                        .map(|c| c.label)
                                        .unwrap_or(want)
                                } else {
                                    want
                                };
                                app.side.focus_on(&label, &app.cfg);
                            }
                            // 抽屉开着才需要抓键盘（搜索输入 / Esc）
                            win::set_key_capture(app.side.open);
                            logln(&format!("频道抽屉: {}", if app.side.open { "展开" } else { "收起" }));
                        }
                        if out.drag {
                            let (mx, my) = win::cursor_pos();
                            let p = app.video.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
                            app.dragging = Some(((mx, my), (p.x, p.y)));
                        }
                        if let Some(c) = out.cmd {
                            app.cmd(c);
                        }
                        app.relayout();
                        app.dirty = false;
                        app.paint();
                        logln(&format!(
                            "点击处理耗时: {:.1}ms（含重排+重绘）",
                            t_click.elapsed().as_secs_f64() * 1000.0
                        ));
                    } else {
                        app.dragging = None;
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let step = match delta {
                        tao::event::MouseScrollDelta::LineDelta(_, y) => y.signum() as i32,
                        tao::event::MouseScrollDelta::PixelDelta(p) => {
                            if p.y.abs() < 1.0 { 0 } else { p.y.signum() as i32 }
                        }
                        _ => 0,
                    };
                    if step != 0 {
                        app.cmd(Cmd::Volume(step * 2));
                    }
                }
                _ => {}
            },
            // 左侧频道抽屉：实测 tao 不投递该窗口的鼠标事件，交互走 hook + 轮询，
            // 见 App::tick_side()。这里只兜住关窗请求。
            Event::WindowEvent { window_id, event, .. } if window_id == side_id => match event {
                WindowEvent::CloseRequested => {
                    app.side.close();
                    app.bar.side_open = false;
                    win::set_key_capture(false);
                    app.dirty = true;
                }
                _ => {}
            },
            _ => {}
        }

        // 点一下画面 → 把控制条叫回来（顺便收起频道抽屉，像真 TV 那样点空白退出）
        if app.shared.click_wake.swap(false, Ordering::Relaxed) || win::take_video_click() {
            if app.side.open {
                app.side.close();
                app.bar.side_open = false;
                win::set_key_capture(false);
                app.dirty = true;
                logln("频道抽屉: 点击画面收起");
            }
            app.show_bar();
        }

        // 控制条自动隐藏 / 音量浮层到期 / 抽屉交互
        app.tick_chrome();
        app.tick_side();
        // 卡顿救场（只在遮罩不是"卡顿态"时自己判断，见函数内部）
        app.tick_stall();

        // 启动遮罩：等网页真的出图（videoWidth>0 且在播）再撤，20 秒兜底；
        // 期间每 ~60ms 重画一次转环（≈16fps），圈圈转起来才看得出在动。
        // 「换台/清晰度」那种透明底转环不自己撤，等 switch_wait / quality_wait 决定。
        if app.cover.visible {
            let switching = app.cover.kind == crate::cover::CoverKind::Switching;
            if !switching && !app.cover_stall {
                let st = app.state();
                let playing = app.shared.playing.load(Ordering::Relaxed);
                let ready = st.vid_w > 0
                    && st.vid_h > 0
                    && playing
                    && app.cover.elapsed() > Duration::from_millis(800);
                if ready {
                    app.hide_cover("出图");
                    app.dirty = true;
                } else if app.cover.elapsed() > Duration::from_secs(20) {
                    app.hide_cover("超时兜底");
                    app.dirty = true;
                }
            }
            if app.cover.visible && app.cover_tick.elapsed() >= Duration::from_millis(60) {
                app.cover_tick = Instant::now();
                app.paint_cover();
            }
        }

        // 画中画被用户从小窗自己的「返回标签页」/ × 关掉时，页面状态会变成 pip=false，
        // 这里把主窗口恢复出来并接着播（顶多滞后 600ms，跟着页面上报节拍走）
        {
            let pip_now = app.shared.state.lock().unwrap().pip;
            if app.pip_was {
                if pip_now {
                    app.pip_seen = true;
                } else if app.pip_seen {
                    // 见过 pip=true 之后又变 false：用户用小窗的「返回标签页」/ × 关掉了
                    app.pip_was = false;
                    app.pip_seen = false;
                    if app.minimized {
                        app.restore_from_pip();
                    }
                } else if app.pip_at.elapsed() > Duration::from_millis(5000) {
                    // 5 秒都没进到画中画（站点拒绝，比如暂停状态不支持），把窗口还回来
                    app.pip_was = false;
                    if app.minimized {
                        app.restore_from_pip();
                    }
                    app.toast("画中画未能开启");
                }
            }
        }

        // 刚切完全屏：系统改外框尺寸是异步的，头几次 relayout 可能还是旧尺寸，
        // 这里在接下来几十拍里反复按真实外框重排，直到画面和窗口对齐（右侧/底部不再露白）
        if app.fs_settle > 0 {
            app.fs_settle -= 1;
            let p = app.video.outer_position().ok();
            let s = app.video.outer_size();
            app.relayout();
            if app.fs_settle == 0 {
                if let Some(p) = p {
                    logln(&format!(
                        "全屏稳定: 外框 ({},{}) {}x{} 网页 {}x{}",
                        p.x, p.y, s.width, s.height, app.web_bounds.0, app.web_bounds.1
                    ));
                }
            }
        }

        // 站点频道清单（网页每 3 秒报一次）同步过来，切台时按索引点
        {
            let l = app.shared.site_list.lock().unwrap();
            if *l != app.site_list {
                app.site_list = l.clone();
                logln(&format!(
                    "站点频道清单: {} 个，第一个是 {:?}",
                    app.site_list.len(),
                    app.site_list.first().cloned().unwrap_or_default()
                ));
                logln(&format!("清单明细: {}", app.site_list.join(" | ")));
                // 抽屉列表直接跟着站点走：顺序一致、VIP 台剔除、其余全要
                if app.cfg.sync_site_channels(&app.site_list) {
                    logln(&format!(
                        "频道列表按站点重建: {} 个（已剔除 VIP 台）",
                        app.cfg.flat_channels().len()
                    ));
                    app.cfg.save();
                }
                app.dirty = true;
            }
        }

        // 网页里的双击 / 滚轮
        if app.shared.dbl_click.swap(false, Ordering::Relaxed) {            app.cmd(Cmd::Fullscreen);
        }
        let page_steps = app.shared.vol_steps.swap(0, Ordering::Relaxed);
        let hook_steps = win::take_wheel_steps();
        let vs = page_steps + hook_steps;
        let (mx, my) = win::cursor_pos();
        let over_side = app.side.open
            && mx >= app.side_pos.0
            && mx < app.side_pos.0 + app.side.canvas.w
            && my >= app.side_pos.1
            && my < app.side_pos.1 + app.side.canvas.h;
        #[cfg(debug_assertions)]
        if hook_steps != 0 {
            crate::logln(&format!(
                "滚轮 hook={hook_steps} page={page_steps} side={} over_side={over_side}",
                app.side.open
            ));
        }
        if vs != 0 {
            // 光标压在频道抽屉上 → 滚轮翻动列表，而不是调音量
            if over_side {
                if app.side.scroll_by(vs) {
                    app.dirty = false;
                    app.paint();
                }
            } else {
                app.cmd(Cmd::Volume(vs));
            }
        }

        // 首屏一有站点清单就立刻把上次看的频道切回去（不再死等 6 秒），
        // 没成 400ms 后重试，直到成功或试满 25 次。
        let want = app.cfg.last_channel.clone();
        let now = Instant::now();
        let due = {
            let mut slot = app.restore_next.lock().unwrap();
            *slot.get_or_insert(now + Duration::from_millis(250))
        };
        if !want.is_empty()
            && !app.restore_ok.load(Ordering::Relaxed)
            && !app.site_list.is_empty()
            && app.restore_tries < 25
            && now >= due
        {
            app.restore_tries += 1;
            // 等这次回调回来再由回调安排下一次，避免同一时刻连续重复切台
            *app.restore_next.lock().unwrap() = Some(now + Duration::from_secs(60));
            // 先按 target 找（站点原始写法最准），再按抽屉里显示的名字找
            let target = app
                .cfg
                .flat_channels()
                .into_iter()
                .find(|c| c.label == want)
                .map(|c| c.target)
                .unwrap_or_default();
            let found = site_idx(&app.site_list, &target).or_else(|| site_idx(&app.site_list, &want));
            if let Some(i) = found {
                let js = web::click_channel_js(i);
                let ok = app.restore_ok.clone();
                let next = app.restore_next.clone();
                let for_log = want.clone();
                let try_no = app.restore_tries;
                let t0 = Instant::now();
                web::eval_cb(&app.web, &js, move |r| {
                    logln(&format!(
                        "恢复频道「{for_log}」#{i} 第 {try_no} 次(耗时 {}ms): {r}",
                        t0.elapsed().as_millis()
                    ));
                    if r.trim_matches('"') == "ok" {
                        ok.store(true, Ordering::Relaxed);
                    } else {
                        *next.lock().unwrap() =
                            Some(Instant::now() + Duration::from_millis(400));
                    }
                });
                app.shared.state.lock().unwrap().channel = want;
                app.dirty = true;
            } else {
                // 清单里暂时没有这个台，过一会儿再试
                *app.restore_next.lock().unwrap() = Some(now + Duration::from_millis(2500));
            }
        }

        // 处理网页侧回调产生的频道步进
        let dirs: Vec<i32> = {
            let mut g = app.pending.lock().unwrap();
            let d = g.clone();
            g.clear();
            d
        };
        for d in dirs {
            app.step_channel(d);
        }

        // 状态变化时重绘
        let st = app.state();
        let sig = (
            st.paused,
            st.muted,
            st.fullscreen,
            st.channel.clone(),
            st.quality.clone(),
        );
        if sig != app.sig {
            app.sig = sig;
            app.dirty = true;
        }
        if app.dirty {
            app.dirty = false;
            app.paint();
        }

        if app.quit {
            // 记住窗口位置尺寸与当前频道
            if !app.shared.state.lock().unwrap().fullscreen {
                let p = app.video.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
                let s = app.video.inner_size();
                if s.width > 200 && s.height > 150 {
                    app.cfg.win = Some([p.x, p.y, s.width as i32, s.height as i32]);
                }
            }
            let ch = app.shared.state.lock().unwrap().channel.clone();
            if !ch.is_empty() {
                app.cfg.last_channel = ch;
            }
            app.cfg.save();
            shared.exit.store(true, Ordering::Relaxed);
            logln("退出");
            *control_flow = ControlFlow::Exit;
        }
    });
}
