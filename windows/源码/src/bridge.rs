//! 控制条（Rust 自绘 UI）与 webview 之间的指令与共享状态。

use std::sync::atomic::{AtomicBool, AtomicI32};
use std::sync::Mutex;

/// 控制条按钮发出的指令。
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum Cmd {
    PlayPause,
    Mute,
    Prev,
    Next,
    Reload,
    Home,
    Pip,
    Fullscreen,
    Minimize,
    Close,
    Channel(String),
    Zoom(f32),
    /// 滚轮调音量（每步 5%）
    Volume(i32),
    /// 切换清晰度（网页侧找站点自己的档位控件点一下，切完回报新档位）
    Quality,
    Eval(String),
}

#[derive(Clone, Debug)]
pub struct PlayerState {
    pub paused: bool,
    pub muted: bool,
    pub volume: f32,
    pub title: String,
    pub channel: String,
    /// 网页里当前高亮的频道名（用户直接在页面上点台时也能反映出来）
    pub site_channel: String,
    pub fullscreen: bool,
    /// 当前清晰度档位（站点播控给的名字，取不到就用分辨率，如 "1080P"）
    pub quality: String,
    /// 是否在站点的画中画小窗里播（点「画中画」后主窗口会最小化，再点一次回来）
    pub pip: bool,
    /// 临时诊断串（全屏时视频的尺寸/填充方式），变化时才写日志
    pub dbg: String,
    /// 网页里 video 的真实分辨率（0 表示还没拿到画面），启动遮罩据此撤掉
    pub vid_w: i32,
    pub vid_h: i32,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            paused: false,
            muted: false,
            volume: 1.0,
            title: String::new(),
            channel: String::new(),
            site_channel: String::new(),
            fullscreen: false,
            quality: String::new(),
            pip: false,
            dbg: String::new(),
            vid_w: 0,
            vid_h: 0,
        }
    }
}

pub struct Shared {
    pub state: Mutex<PlayerState>,
    pub exit: AtomicBool,
    /// 网页里双击视频画面 → 切全屏
    pub dbl_click: AtomicBool,
    /// 网页里鼠标滚轮调音量（累积步数，正数加、负数减）
    pub vol_steps: AtomicI32,
    /// 点了一下画面（控制条收起时用来把它叫回来）
    pub click_wake: AtomicBool,
    /// 网页报上来的频道清单（顺序和站点上的一致，切台按索引点）
    pub site_list: Mutex<Vec<String>>,
    /// 网页里 video 的 readyState：0 = 换流中/还没数据，>=2 表示已经能出图
    pub rs: AtomicI32,
    /// 画面真的出图了（!paused && readyState>=2 && 没播完）
    pub playing: AtomicBool,
    /// 用户刚切过清晰度，档位已经写进 state，等主循环记进 config
    pub quality_pick: AtomicBool,
    /// 后台 JS 回调想弹一条提示气泡（主循环取走再画到 OSD 上）
    pub notice: Mutex<Option<String>>,
    /// 刚落下的清晰度目标（档位头, 全名）：主循环据此等"站点真的切完"再换按钮文字
    pub quality_target: Mutex<Option<(String, String)>>,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(PlayerState::default()),
            exit: AtomicBool::new(false),
            dbl_click: AtomicBool::new(false),
            vol_steps: AtomicI32::new(0),
            click_wake: AtomicBool::new(false),
            site_list: Mutex::new(Vec::new()),
            rs: AtomicI32::new(0),
            playing: AtomicBool::new(false),
            quality_pick: AtomicBool::new(false),
            notice: Mutex::new(None),
            quality_target: Mutex::new(None),
        }
    }
}
