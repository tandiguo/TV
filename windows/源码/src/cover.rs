//! 启动/缓冲遮罩：把网页本身的原始页面（顶部导航、右侧频道栏、节目单、灰色播放键）
//! 整个盖住，只画一块黑底 + 一圈金色转环 + 一行文案，等画面真的出来再撤掉。
//!
//! 为什么要单独一层窗口：网页是 WebView2 子窗口，页面在脚本注入生效之前
//! 会先按站点自己的排版画出来（白底导航 + 频道列表 + 节目单），启动那几秒
//! 看到的就是这个"网站页面"，不像个电视软件。盖一层和提示条同一套做法的
//! 分层窗口（Rust 自绘、鼠标穿透、不抢焦点）就能彻底盖住它。
//!
//! 三种用法：
//! - 启动、换源重载：黑底 + 转环 + 「加载中」
//! - 播放中途卡住：黑底 + 转环 + 「缓存中…」
//! - 换台 / 切清晰度：**不铺黑底、不写任何字**，只在画面正中转同一圈金环
//!   （位置、大小、粗细、转速和启动时那一圈完全一致）。画面继续可见，
//!   切清晰度时甚至一直在播；「正在/已经换台…」这些字交给底部提示条。

use crate::bar::GOLD;
use crate::canvas::{Canvas, Col, R};
use std::time::{Duration, Instant};

/// 超过这个时间还没出图，补一句安抚文案（多半是网络慢）
const SLOW_MS: u64 = 8000;

/// 遮罩上写什么
#[derive(Clone, Copy, PartialEq)]
pub enum CoverKind {
    /// 启动、换源重载
    Loading,
    /// 播放中途卡住、缓冲中
    Buffering,
    /// 换台、切清晰度：全透明，只转环（不画任何文字）
    Switching,
}

pub struct Cover {
    pub canvas: Canvas,
    /// 遮罩出现的时刻（转环相位、慢速文案都按它算）
    pub t0: Instant,
    pub visible: bool,
    pub kind: CoverKind,
}

impl Cover {
    pub fn new() -> Self {
        Self {
            canvas: Canvas::new(1, 1, 14),
            t0: Instant::now(),
            visible: false,
            kind: CoverKind::Loading,
        }
    }

    pub fn show(&mut self) {
        self.show_as(CoverKind::Loading);
    }

    /// 重新盖住（启动 / 换源重载 / 卡住缓冲）
    pub fn show_as(&mut self, kind: CoverKind) {
        self.kind = kind;
        self.t0 = Instant::now();
        self.visible = true;
    }

    /// 换台 / 切清晰度：不铺黑底、不写字，只转环（`why` 只用来打日志）
    pub fn show_switch(&mut self, _why: &str) {
        self.kind = CoverKind::Switching;
        self.t0 = Instant::now();
        self.visible = true;
    }

    pub fn hide(&mut self) {
        self.visible = false;
    }

    pub fn elapsed(&self) -> Duration {
        self.t0.elapsed()
    }

    /// 转环：底环很淡，亮弧一段在转，和金弧观感一致
    fn ring(&mut self, cx: f32, cy: f32, r: f32, th: f32) {
        self.canvas
            .circle_stroke(cx, cy, r, th * 0.55, Col::new(255, 206, 122), 0.13);
        // 【注意】Canvas::arc 收的是**弧度**（icons 里也是按弧度调的）。
        // 之前这里传的是角度，弧线被画成一圈乱线，看着就是"一个不动的整圆"。
        // 0.00873 rad/ms ≈ 0.5°/ms ≈ 一圈 0.72 秒，看着就是在转。
        const TAU: f32 = std::f32::consts::TAU;
        let phase = (self.elapsed().as_millis() as f32) * 0.00873 % TAU;
        let span = std::f32::consts::PI * 0.55; // ≈ 100°
        self.canvas
            .arc(cx, cy, r, phase, phase + span, th, GOLD, 0.95);
        // 弧两端补两个小圆点，看着像圆头，边转边不"掉渣"
        let r2 = th * 0.5;
        for a in [phase, phase + span] {
            self.canvas.circle(cx + r * a.cos(), cy + r * a.sin(), r2, GOLD, 0.95);
        }
    }

    /// 黑底 + 一段金色转动弧 + 文案；转环靠 t0 算相位，不用额外状态
    pub fn paint(&mut self, scale: f32) {
        let s = scale.max(1.0);
        let (w, h) = (self.canvas.w as f32, self.canvas.h as f32);
        self.canvas.clear();

        if self.kind == CoverKind::Switching {
            return self.paint_switch(s, w, h);
        }

        // 纯黑铺满：盖住网页原页面，也和视频黑边同一个色
        self.canvas
            .fill_round_rect(R::new(0.0, 0.0, w, h), 0.0, Col::new(0, 0, 0), 1.0);

        let cx = w * 0.5;
        let cy = h * 0.5 - 12.0 * s;
        let r = 24.0 * s;
        let th = 3.4 * s;
        self.ring(cx, cy, r, th);

        let slow = self.elapsed().as_millis() as u64 >= SLOW_MS;
        let (text, slow_text, tail) = match self.kind {
            CoverKind::Buffering => (
                "缓存中…",
                "网络有点慢，正在继续缓冲…",
                "一直卡会提示你降低清晰度",
            ),
            _ => ("加载中", "网络有点慢，正在继续加载…", "按「频道」可以换个台"),
        };
        let font = (15.0 * s).round() as i32;
        let box_h = 24.0 * s;
        let ty = cy + r + 12.0 * s;
        self.canvas.text_center(
            R::new(0.0, ty, w, box_h),
            if slow { slow_text } else { text },
            font,
            Col::new(255, 244, 222),
            false,
        );
        if slow {
            let font2 = (12.0 * s).round() as i32;
            self.canvas.text_center(
                R::new(0.0, ty + box_h + 2.0 * s, w, 20.0 * s),
                tail,
                font2,
                Col::new(235, 222, 200),
                false,
            );
        }
    }

    /// 换台 / 切清晰度：画面完全不动，只在正中间转**和启动时完全一样**那一圈金环。
    /// 不出方框、不写字（用户明确要求只留圈）；圈下垫一层很淡的暗影，
    /// 免得压在亮画面上看不见，但观感上仍是"一个圈"而不是一块卡片。
    fn paint_switch(&mut self, s: f32, _w: f32, h: f32) {
        let cx = self.canvas.w as f32 * 0.5;
        let cy = h * 0.5 - 12.0 * s;
        let r = 24.0 * s;
        let th = 3.4 * s;
        // 极淡暗环当底衬（只比环粗一圈，不形成可见方框）
        self.canvas
            .circle_stroke(cx, cy, r, th * 1.8, Col::new(0, 0, 0), 0.30);
        self.ring(cx, cy, r, th);
    }
}
