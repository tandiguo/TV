//! 悬浮控制条：布局、绘制、命中测试。全部使用画布图元自绘。

use crate::bridge::{Cmd, PlayerState};
use crate::canvas::{Canvas, Col, R};
use crate::config::Config;
use crate::icons::{draw as draw_icon, Icon};

pub const MARGIN: f32 = 14.0;
pub const BAR_H: f32 = 52.0;
const GAP: f32 = 8.0;
const PAD: f32 = 10.0;

/// 流金配色：暖白色文字 + 金色描边，压在更透的玻璃上
pub const GOLD: Col = Col::new(246, 199, 88);
#[allow(dead_code)]
const GOLD_DIM: Col = Col::new(228, 196, 140);
const WARM_WHITE: Col = Col::new(255, 244, 222);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Channels,
    Quality,
    PlayPause,
    Prev,
    Next,
    Mute,
    Pip,
    Fullscreen,
    Minimize,
    Close,
}

struct BtnDef {
    icon: Icon,
    label: &'static str,
    alt: Option<&'static str>,
    act: Act,
    base: f32,
}

// 顺序按用户指定：频道 → 清晰度 → 上个频道 → 播放/暂停 → 下个频道 → 静音 → 画中画 → 全屏 → 最小化 → 关闭
const BTNS: &[BtnDef] = &[
    BtnDef { icon: Icon::Grid, label: "频道", alt: None, act: Act::Channels, base: 84.0 },
    BtnDef { icon: Icon::Quality, label: "清晰度", alt: None, act: Act::Quality, base: 104.0 },
    BtnDef { icon: Icon::Prev, label: "上个频道", alt: None, act: Act::Prev, base: 110.0 },
    BtnDef { icon: Icon::Pause, label: "暂停", alt: Some("播放"), act: Act::PlayPause, base: 96.0 },
    BtnDef { icon: Icon::Next, label: "下个频道", alt: None, act: Act::Next, base: 110.0 },
    BtnDef { icon: Icon::VolumeOn, label: "静音", alt: Some("取消静音"), act: Act::Mute, base: 92.0 },
    BtnDef { icon: Icon::Pip, label: "画中画", alt: None, act: Act::Pip, base: 96.0 },
    BtnDef { icon: Icon::Fullscreen, label: "全屏", alt: None, act: Act::Fullscreen, base: 90.0 },
    BtnDef { icon: Icon::Minimize, label: "最小化", alt: None, act: Act::Minimize, base: 96.0 },
    BtnDef { icon: Icon::Close, label: "关闭", alt: None, act: Act::Close, base: 88.0 },
];

pub struct ClickOut {
    pub cmd: Option<Cmd>,
    pub save: bool,
    pub drag: bool,
    /// 点了「频道」按钮：切换左侧竖抽屉
    pub toggle_side: bool,
}

impl ClickOut {
    fn none() -> Self {
        Self {
            cmd: None,
            save: false,
            drag: false,
            toggle_side: false,
        }
    }
}

/// 站点文本（如 `CCTV1`）与配置文本（如 `CCTV-1 综合`）之间的宽松比较键：
/// 只取第一个空格前的台号部分，去掉横线、下划线、间隔号后统一大写。
pub(crate) fn ch_key(s: &str) -> String {
    s.split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | '·' | ':' | '：'))
        .collect::<String>()
        .to_uppercase()
}

pub struct Bar {
    pub canvas: Canvas,
    pub scale: f32,
    hover_btn: Option<usize>,
    buttons: Vec<(R, Act)>,
    bar_rect: R,
    /// 按钮宽度/字号的总缩放系数（窗口窄时才压缩）
    k: f32,
    /// 上次打布局日志时的画布宽度（只在尺寸变化时打一次）
    last_w: f32,
    pub status: String,
    /// 左侧频道抽屉是否打开（由主循环同步过来，仅用于按钮高亮）
    pub side_open: bool,
}

impl Bar {
    pub fn new(scale: f32) -> Self {
        let s = scale.max(1.0);
        let h = Self::height_for(scale);
        Self {
            canvas: Canvas::new((900.0 * s) as i32, h, (14.0 * s) as i32),
            scale,
            hover_btn: None,
            buttons: Vec::new(),
            bar_rect: R::default(),
            k: 1.0,
            last_w: -1.0,
            status: String::new(),
            side_open: false,
        }
    }

    pub fn height_for(scale: f32) -> i32 {
        ((MARGIN * 2.0 + BAR_H) * scale.max(1.0)) as i32
    }

    /// k=1 时玻璃条的宽度（物理像素）。主循环按它决定分层窗口画布多大，
    /// 画布只比玻璃条大一圈留给阴影，窗口不会在画面下方留一条空条。
    pub fn natural_w(scale: f32) -> f32 {
        let total: f32 = BTNS.iter().map(|b| b.base).sum();
        let gaps = GAP * (BTNS.len() as f32 - 1.0);
        (PAD * 2.0 + total + gaps) * scale.max(1.0)
    }

    /// 玻璃条外侧留给投影的余量（物理像素）。投影做得很紧，否则分层画布在黑底上
    /// 会留下比玻璃条大一圈的淡色方块，看着就是个"方框"。
    pub fn shadow_pad(scale: f32) -> i32 {
        (4.0 * scale.max(1.0)) as i32
    }

    fn px(&self, v: f32) -> f32 {
        v * self.scale
    }

    pub fn set_scale(&mut self, scale: f32) {
        if (scale - self.scale).abs() > 0.01 && scale > 0.0 {
            self.scale = scale;
        }
    }

    pub fn paint(&mut self, cfg: &Config, st: &PlayerState) {
        let (cw, ch) = (self.canvas.w as f32, self.canvas.h as f32);
        self.canvas.clear();

        let m = self.px(MARGIN);
        let bh = self.px(BAR_H);
        // 玻璃条宽度按按钮的自然尺寸算（k=1 就是设计宽度），整体在窗口底部水平居中；
        // 只有窗口窄到放不下时才整体压缩，窗口再宽也不会把条撑满整屏。
        let total: f32 = BTNS.iter().map(|b| b.base).sum();
        let gaps = GAP * (BTNS.len() as f32 - 1.0);
        let natural = (PAD * 2.0 + total + gaps) * self.scale;
        // 画布就是照玻璃条自然宽开的（只多一圈几个像素的阴影余量），
        // 所以画布够宽时 k 恒为 1；只有窗口窄到画布被夹住时才压缩按钮。
        let avail_l = if cw + 1.0 >= natural {
            natural
        } else {
            (cw - m * 2.0).max(200.0)
        };
        let k = if natural <= avail_l {
            1.0
        } else {
            (((avail_l / self.scale) - PAD * 2.0 - gaps) / total).max(0.40)
        };
        self.k = k;
        let barw = ((PAD * 2.0 + total * k + gaps) * self.scale).min(avail_l);
        let bx = (cw - barw) * 0.5;
        self.bar_rect = R::new(bx, ch - m - bh, barw, bh);
        if (self.last_w - cw).abs() > 1.0 {
            crate::logln(&format!(
                "控制条布局: 画布={cw}x{ch} 缩放={:.3} k={k:.3} 玻璃宽={barw:.1} 左边={bx:.1} 右边={:.1}",
                self.scale,
                bx + barw
            ));
            self.last_w = cw;
        }

        // 阴影：只做贴边的三圈极淡投影，不做大范围扩散，避免画布边缘在深色画面上显形
        self.canvas.shadow_round_rect(
            self.bar_rect,
            self.px(20.0),
            3,
            self.px(1.1),
            0.05,
        );
        // 流金玻璃底：高透明，暖棕金底色 + 金色描边和暖白字撑住对比度
        self.canvas
            .fill_round_rect(self.bar_rect, self.px(20.0), Col::new(26, 19, 9), 0.34);
        // 上半段再叠一层金光，做出玻璃的竖向渐变（上亮下暗）。
        // 逐行衰减、没有下边缘，才不会在玻璃中间留一条横线。
        self.canvas
            .glow_top(self.bar_rect, self.px(20.0), Col::new(255, 206, 122), 0.06, self.bar_rect.h * 0.55);
        // 描边：全周一圈 1 物理像素的细金线，四边等粗（不再单独画顶部高光线，
        // 那样上边会比左右下三边显粗）
        self.canvas.stroke_round_rect(
            self.bar_rect.shrink(0.5),
            self.px(20.0),
            1.0,
            GOLD,
            0.40,
        );

        self.paint_buttons(cfg, st);
    }

    fn paint_buttons(&mut self, _cfg: &Config, st: &PlayerState) {
        self.buttons.clear();
        let k = self.k;
        let font = (14.0 * k * self.scale).max(9.0);
        let isz = (16.0 * k * self.scale).max(10.0);
        // 按钮比控制条矮一圈，四周留白，贴近参考图那种独立胶囊
        let bh = (self.bar_rect.h - self.px(14.0)).max(self.px(20.0));
        let radius = bh * 0.30;
        let mut x = self.bar_rect.x + self.px(PAD);
        let cy = self.bar_rect.cy();

        for (i, b) in BTNS.iter().enumerate() {
            let w = b.base * k * self.scale;
            let r = R::new(x, cy - bh * 0.5, w, bh);
            x += w + self.px(GAP);
            if r.right() > self.bar_rect.right() - self.px(PAD) + 0.5 {
                break;
            }
            let hovered = self.hover_btn == Some(i);
            let active = match b.act {
                Act::PlayPause => st.paused,
                Act::Mute => st.muted,
                Act::Channels => self.side_open,
                Act::Fullscreen => st.fullscreen,
                _ => false,
            };

            // 底：常态淡淡的金色填充 + 一圈金色描边，像参考图里每个按钮独立的框
            let (fill_a, stroke_a) = if active {
                (0.26, 0.62)
            } else if hovered {
                (0.14, 0.36)
            } else {
                (0.07, 0.18)
            };
            let tint = if hovered && b.act == Act::Close {
                Col::new(214, 69, 69)
            } else if active {
                GOLD
            } else {
                Col::new(255, 236, 196)
            };
            self.canvas.fill_round_rect(r, radius, tint, fill_a);
            // 按钮描边也做成 1 物理像素，跟控制条外圈同一种粗细
            self.canvas.stroke_round_rect(
                r.shrink(0.5),
                radius,
                1.0,
                if active { Col::new(255, 226, 150) } else { GOLD },
                stroke_a,
            );

            let icon = match b.act {
                Act::PlayPause if st.paused => Icon::Play,
                Act::Mute if st.muted => Icon::VolumeOff,
                _ => b.icon,
            };
            let label: String = match b.act {
                Act::PlayPause if st.paused => b.alt.unwrap_or(b.label).to_string(),
                Act::Mute if st.muted => b.alt.unwrap_or(b.label).to_string(),
                // 清晰度按钮直接显示当前档位，点一下切下一档
                Act::Quality if !st.quality.is_empty() => st.quality.clone(),
                _ => b.label.to_string(),
            };

            // 图标 + 文字在按钮内整体居中
            let (tw, _) = self.canvas.text_size(&label, font.round() as i32, false);
            let gap_it = self.px(6.0);
            let content_w = isz + gap_it + tw;
            let mut cx = r.cx() - content_w * 0.5;
            let col = if active { GOLD } else { WARM_WHITE };
            draw_icon(&mut self.canvas, icon, cx + isz * 0.5, cy, isz, col, 0.96);
            cx += isz + gap_it;
            self.canvas
                .text_left_center(cx, cy, &label, font.round() as i32, col, false);
            self.buttons.push((r, b.act));
        }
    }

    fn hit_btn(&self, x: f32, y: f32) -> Option<usize> {
        for (i, (r, _)) in self.buttons.iter().enumerate() {
            if r.contains(x, y) {
                return Some(i);
            }
        }
        None
    }

    /// 返回是否需要重绘
    pub fn on_move(&mut self, x: f32, y: f32) -> bool {
        let hb = self.hit_btn(x, y);
        let changed = hb != self.hover_btn;
        self.hover_btn = hb;
        changed
    }

    pub fn clear_hover(&mut self) {
        self.hover_btn = None;
    }

    pub fn on_click(&mut self, x: f32, y: f32, _cfg: &mut Config) -> ClickOut {
        #[cfg(debug_assertions)]
        crate::logln(&format!(
            "CLICK at ({x:.0},{y:.0}) btn={:?} canvas={}x{}",
            self.hit_btn(x, y),
            self.canvas.w,
            self.canvas.h
        ));
        let mut out = ClickOut::none();
        if let Some(i) = self.hit_btn(x, y) {
            if let Some((_, act)) = self.buttons.get(i) {
                match act {
                    Act::Channels => out.toggle_side = true,
                    Act::PlayPause => out.cmd = Some(Cmd::PlayPause),
                    Act::Prev => out.cmd = Some(Cmd::Prev),
                    Act::Next => out.cmd = Some(Cmd::Next),
                    Act::Mute => out.cmd = Some(Cmd::Mute),
                    Act::Quality => out.cmd = Some(Cmd::Quality),
                    Act::Pip => out.cmd = Some(Cmd::Pip),
                    Act::Fullscreen => out.cmd = Some(Cmd::Fullscreen),
                    Act::Minimize => out.cmd = Some(Cmd::Minimize),
                    Act::Close => out.cmd = Some(Cmd::Close),
                }
            }
            return out;
        }
        if self.bar_rect.contains(x, y) {
            out.drag = true;
        }
        out
    }
}
