//! 音量提示浮层 + 通用提示条：都画成同一种「流金玻璃胶囊」。
//! 同样是 Rust 自绘 + 分层窗口，和网页无关。

use crate::canvas::{Canvas, Col, R};
use crate::icons::{draw as draw_icon, Icon};
use std::time::{Duration, Instant};

/// 画布固定一套尺寸（音量胶囊和提示条共用），换内容不重设窗口
const W: f32 = 520.0;
const H: f32 = 66.0;
/// 音量胶囊停留时长：动作完成后还要「看得到」几秒，太快看不见
const HOLD_MS: u64 = 3000;
/// 普通提示（播放/静音/清晰度）停留时长：动作完成后过几秒才消失
const TOAST_MS: u64 = 3200;
const TOAST_W: f32 = 520.0;

pub struct Osd {
    pub canvas: Canvas,
    pub scale: f32,
    pub until: Option<Instant>,
    /// 0.0 ~ 1.0
    pub value: f32,
    pub muted: bool,
    /// 非空时显示一句提示（换台/清晰度），优先于音量条
    pub toast: Option<String>,
    /// 常挂提示：「暂停中」「静音中」这种要一直显示到状态改变的
    pub sticky: bool,
    /// 音量胶囊最后一次弹出的时刻（常挂提示要等它先活完自己的几秒）
    pub shown_at: Option<Instant>,
}

impl Osd {
    pub fn new(scale: f32) -> Self {
        let mut canvas = Canvas::new(1, 1, (14.0 * scale) as i32);
        let w = (W * scale) as i32;
        let h = (H * scale) as i32;
        canvas.resize(w, h);
        Self {
            canvas,
            scale,
            until: None,
            value: 1.0,
            muted: false,
            toast: None,
            sticky: false,
            shown_at: None,
        }
    }

    fn px(&self, v: f32) -> f32 {
        v * self.scale
    }

    pub fn set_scale(&mut self, scale: f32) {
        if (scale - self.scale).abs() > 0.01 && scale > 0.0 {
            self.scale = scale;
            let w = (W * scale) as i32;
            let h = (H * scale) as i32;
            self.canvas.resize(w, h);
        }
    }

    /// 显示一次（value 0~1）
    pub fn show(&mut self, value: f32, muted: bool) {
        // 画布尺寸和提示条一致，切到音量模式不用重新 resize 窗口
        let w = (W * self.scale) as i32;
        let h = (H * self.scale) as i32;
        if self.canvas.w != w || self.canvas.h != h {
            self.canvas.resize(w, h);
        }
        self.toast = None;
        self.sticky = false;
        self.value = value.clamp(0.0, 1.0);
        self.muted = muted;
        self.until = Some(Instant::now() + Duration::from_millis(HOLD_MS));
        self.shown_at = Some(Instant::now());
    }

    /// 弹一句提示（换台、清晰度这类"点完马上要有反应"的反馈）。
    /// 站点换流本身要几百毫秒，先把字飘出来，手感立刻就不一样了。
    /// 画布尺寸固定一次（够宽），换文案不再重设窗口——每次 resize 都要走
    /// SetWindowPos + 重新分配 DIB，点一下多花十几毫秒不值得。
    pub fn toast(&mut self, s: &str) {
        self.toast_hold(s, TOAST_MS);
    }

    /// 同上，但自己定停留时长：换台这种要等站点换流的，
    /// 让它一直挂着、等画面真出图再由主循环撤掉。
    pub fn toast_hold(&mut self, s: &str, ms: u64) {
        self.sticky = false;
        self.set_toast(s, ms);
    }

    /// 常挂提示：一直显示到状态改变为止（暂停中 / 静音中）。
    pub fn hold(&mut self, s: &str) {
        // 时长期设成很长，靠主循环发现状态变了再撤
        self.set_toast(s, 6 * 3600 * 1000);
        self.sticky = true;
    }

    fn set_toast(&mut self, s: &str, ms: u64) {
        let w = (TOAST_W * self.scale) as i32;
        let h = (H * self.scale) as i32;
        if self.canvas.w != w || self.canvas.h != h {
            self.canvas.resize(w, h);
        }
        self.toast = Some(s.to_string());
        self.until = Some(Instant::now() + Duration::from_millis(ms));
    }

    pub fn visible(&self) -> bool {
        matches!(self.until, Some(t) if Instant::now() < t)
    }

    pub fn hide(&mut self) {
        self.until = None;
        self.toast = None;
        self.sticky = false;
    }

    pub fn paint(&mut self) {
        if self.toast.is_some() {
            self.paint_toast();
            return;
        }
        let (cw, ch) = (self.canvas.w as f32, self.canvas.h as f32);
        self.canvas.clear();
        // 音量胶囊：完全套用提示条那套玻璃（同样的圆角、同样的底色、同样 1 物理 px 金线），
        // 只是里面装的是一根喇叭 + 百分比 + 一条细进度。
        let font = (15.0 * self.scale).round() as i32;
        let text = if self.muted {
            "已静音".to_string()
        } else {
            format!("音量 {:.0}%", self.value * 100.0)
        };
        let (tw, _th) = self.canvas.text_size(&text, font, false);
        let box_w = (tw + self.px(76.0)).min(cw - self.px(10.0));
        let box_h = self.px(44.0).min(ch - self.px(4.0));
        let rect = R::new((cw - box_w) * 0.5, (ch - box_h) * 0.5, box_w, box_h);
        let radius = self.px(18.0).min(box_h * 0.5);
        self.canvas.shadow_round_rect(rect, radius, 3, self.px(1.1), 0.05);
        self.canvas
            .fill_round_rect(rect, radius, Col::new(26, 19, 9), 0.34);
        self.canvas.glow_top(
            rect,
            radius,
            Col::new(255, 206, 122),
            0.06,
            rect.h * 0.55,
        );
        self.canvas
            .stroke_round_rect(rect.shrink(0.5), radius, 1.0, crate::bar::GOLD, 0.40);

        // 喇叭 + 文字作为一个整体水平居中
        let ic = self.px(17.0);
        let gap = self.px(7.0);
        let group = ic + gap + tw;
        let gx = rect.cx() - group * 0.5;
        let line_y = rect.cy() - self.px(3.0);
        draw_icon(
            &mut self.canvas,
            if self.muted || self.value <= 0.001 {
                Icon::VolumeOff
            } else {
                Icon::VolumeOn
            },
            gx + ic * 0.5,
            line_y,
            ic,
            Col::new(255, 244, 222),
            0.92,
        );
        self.canvas.text_left_center_a(
            gx + ic + gap,
            line_y,
            &text,
            font,
            Col::new(255, 244, 222),
            false,
            1.0,
        );

        // 细进度：贴在胶囊内侧底部，金色，未播放部分是淡淡的暖白
        let tr_h = self.px(3.0);
        let track = R::new(
            rect.x + self.px(16.0),
            rect.bottom() - self.px(9.0),
            rect.w - self.px(32.0),
            tr_h,
        );
        self.canvas
            .fill_round_rect(track, tr_h * 0.5, Col::gray(255), 0.16);
        let fill_w = (track.w * if self.muted { 0.0 } else { self.value }).max(0.0);
        if fill_w > 1.0 {
            self.canvas.fill_round_rect(
                R::new(track.x, track.y, fill_w, tr_h),
                tr_h * 0.5,
                crate::bar::GOLD,
                0.85,
            );
        }
    }

    fn paint_toast(&mut self) {
        let text = self.toast.clone().unwrap_or_default();
        let (cw, ch) = (self.canvas.w as f32, self.canvas.h as f32);
        self.canvas.clear();
        let font = (15.0 * self.scale).round() as i32;
        // 气泡里只放字：转圈统一交给画面中间那圈「和启动时一样」的金环（见 cover.rs）
        let (tw, _th) = self.canvas.text_size(&text, font, false);
        let box_w = (tw + self.px(46.0)).min(cw - self.px(10.0));
        // 高度、圆角、底色、描边全部对齐底部控制条那套玻璃，
        // 只是更矮更宽一点，看着就是"从控制条里飘出来的一句话"
        let box_h = self.px(44.0).min(ch - self.px(4.0));
        let rect = R::new((cw - box_w) * 0.5, (ch - box_h) * 0.5, box_w, box_h);
        let radius = self.px(18.0).min(box_h * 0.5);
        self.canvas.shadow_round_rect(rect, radius, 3, self.px(1.1), 0.05);
        self.canvas
            .fill_round_rect(rect, radius, Col::new(26, 19, 9), 0.34);
        self.canvas.glow_top(
            rect,
            radius,
            Col::new(255, 206, 122),
            0.06,
            rect.h * 0.55,
        );
        self.canvas
            .stroke_round_rect(rect.shrink(0.5), radius, 1.0, crate::bar::GOLD, 0.40);
        self.canvas
            .text_center(rect, &text, font, Col::new(255, 244, 222), false);
    }
}
