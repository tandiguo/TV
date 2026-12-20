//! 控制条图标：全部用画布图元手绘（无字体、无图片资源）。

use crate::canvas::{Canvas, Col};

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Icon {
    Gear,
    Grid,
    Pause,
    Play,
    Prev,
    Next,
    VolumeOn,
    VolumeOff,
    Refresh,
    Pip,
    Fullscreen,
    Minimize,
    Close,
    Search,
    /// 三根递增竖条（清晰度档位）
    Quality,
    /// 空心星（未收藏）
    Star,
    /// 实心星（已收藏）
    StarOn,
    /// 三横线列表（频道页签）
    List,
}

struct P {
    cx: f32,
    cy: f32,
    s: f32,
}

impl P {
    fn x(&self, v: f32) -> f32 {
        self.cx + v * self.s
    }
    fn y(&self, v: f32) -> f32 {
        self.cy + v * self.s
    }
}

pub fn draw(c: &mut Canvas, icon: Icon, cx: f32, cy: f32, size: f32, col: Col, alpha: f32) {
    let p = P { cx, cy, s: size };
    let lw = (size * 0.115).max(1.3);
    match icon {
        Icon::Gear => {
            c.circle_stroke(p.cx, p.cy, size * 0.24, lw, col, alpha);
            for i in 0..8 {
                let a = std::f32::consts::TAU * (i as f32) / 8.0 + 0.2;
                c.line(
                    p.x(a.cos() * 0.33),
                    p.y(a.sin() * 0.33),
                    p.x(a.cos() * 0.48),
                    p.y(a.sin() * 0.48),
                    lw * 0.9,
                    col,
                    alpha,
                );
            }
            c.circle(p.cx, p.cy, size * 0.07, col, alpha);
        }
        Icon::Grid => {
            // 四宫格：p.x()/p.y() 内部已经乘过 size，这里只能传比例，不能再乘 size
            // （原来写 size*0.34 再进 p.x，等于乘了两次，方块被甩到画布外，按钮上就"没有图标"）
            let w = size * 0.26;
            let gp = size * 0.10;
            let total = w * 2.0 + gp;
            for (dx, dy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let bx = p.cx - total * 0.5 + if dx < 0.0 { 0.0 } else { w + gp };
                let by = p.cy - total * 0.5 + if dy < 0.0 { 0.0 } else { w + gp };
                c.fill_round_rect(crate::canvas::R::new(bx, by, w, w), w * 0.28, col, alpha);
            }
        }
        Icon::List => {
            // 三条横线 + 左侧圆点，16px 下也比四宫格认得出来
            let w = size * 0.46;
            for (i, yy) in [-0.24_f32, 0.0, 0.24].into_iter().enumerate() {
                let dot = size * 0.07;
                c.circle(p.x(-0.30), p.y(yy), dot, col, alpha);
                c.fill_round_rect(
                    crate::canvas::R::new(
                        p.x(-0.14),
                        p.y(yy) - size * 0.045,
                        w,
                        size * 0.09,
                    ),
                    size * 0.045,
                    col,
                    if i == 1 { alpha } else { alpha * 0.85 },
                );
            }
        }
        Icon::Pause => {
            let h = size * 0.52;
            let w = size * 0.13;
            for dx in [-0.16_f32, 0.16] {
                c.fill_round_rect(
                    crate::canvas::R::new(p.x(dx) - w * 0.5, p.y(0.0) - h * 0.5, w, h),
                    w * 0.35,
                    col,
                    alpha,
                );
            }
        }
        Icon::Play => {
            c.tri(
                (p.x(-0.2), p.y(-0.3)),
                (p.x(0.3), p.y(0.0)),
                (p.x(-0.2), p.y(0.3)),
                col,
                alpha,
            );
        }
        Icon::Prev => {
            let h = size * 0.52;
            c.fill_round_rect(
                crate::canvas::R::new(p.x(-0.3), p.y(0.0) - h * 0.5, size * 0.1, h),
                size * 0.03,
                col,
                alpha,
            );
            c.tri(
                (p.x(0.28), p.y(-0.27)),
                (p.x(-0.14), p.y(0.0)),
                (p.x(0.28), p.y(0.27)),
                col,
                alpha,
            );
        }
        Icon::Next => {
            let h = size * 0.52;
            c.fill_round_rect(
                crate::canvas::R::new(p.x(0.2), p.y(0.0) - h * 0.5, size * 0.1, h),
                size * 0.03,
                col,
                alpha,
            );
            c.tri(
                (p.x(-0.28), p.y(-0.27)),
                (p.x(0.14), p.y(0.0)),
                (p.x(-0.28), p.y(0.27)),
                col,
                alpha,
            );
        }
        Icon::VolumeOn | Icon::VolumeOff => {
            // 喇叭
            let pts = [
                (p.x(-0.42), p.y(-0.14)),
                (p.x(-0.24), p.y(-0.14)),
                (p.x(-0.04), p.y(-0.33)),
                (p.x(-0.04), p.y(0.33)),
                (p.x(-0.24), p.y(0.14)),
                (p.x(-0.42), p.y(0.14)),
            ];
            c.fill_shape(
                crate::canvas::R::new(p.x(-0.45), p.y(-0.36), size * 0.44, size * 0.72),
                col,
                alpha,
                |px, py| point_in_poly(px, py, &pts),
            );
            if icon == Icon::VolumeOn {
                c.arc(p.x(0.02), p.cy, size * 0.2, -0.85, 0.85, lw * 0.85, col, alpha);
                c.arc(p.x(0.02), p.cy, size * 0.36, -0.8, 0.8, lw * 0.75, col, alpha * 0.75);
            } else {
                c.line(p.x(0.08), p.y(-0.22), p.x(0.44), p.y(0.22), lw, col, alpha);
                c.line(p.x(0.44), p.y(-0.22), p.x(0.08), p.y(0.22), lw, col, alpha);
            }
        }
        Icon::Refresh => {
            c.arc(p.cx, p.cy, size * 0.37, -1.15, 2.95, lw, col, alpha);
            let a = 2.95_f32;
            let tip = (p.x(a.cos() * 0.37), p.y(a.sin() * 0.37));
            c.tri(
                (tip.0 + size * 0.03, tip.1 - size * 0.02),
                (tip.0 - size * 0.19, tip.1 - size * 0.01),
                (tip.0 + size * 0.03, tip.1 + size * 0.16),
                col,
                alpha,
            );
        }
        Icon::Quality => {
            // 三根递增竖条：一眼看出是「清晰度 / 画质」
            let hs = [0.30_f32, 0.46, 0.62];
            let w = size * 0.15;
            for (i, hh) in hs.iter().enumerate() {
                let x = p.x(-0.32 + i as f32 * 0.24);
                let hgt = size * hh;
                c.fill_round_rect(
                    crate::canvas::R::new(x, p.y(0.32) - hgt, w, hgt),
                    w * 0.32,
                    col,
                    if i == 2 { alpha } else { alpha * 0.7 },
                );
            }
        }
        Icon::Pip => {
            c.stroke_round_rect(
                crate::canvas::R::new(p.cx - size * 0.41, p.cy - size * 0.31, size * 0.82, size * 0.62),
                size * 0.1,
                lw,
                col,
                alpha,
            );
            c.fill_round_rect(
                crate::canvas::R::new(p.cx - size * 0.01, p.cy + size * 0.0, size * 0.33, size * 0.22),
                size * 0.05,
                col,
                alpha,
            );
        }
        Icon::Fullscreen => {
            // 四个角括号（向外张开的方框角）。同理：角点坐标直接算，别再过 p.x()——
            // 原来的 size*0.4 进 p.x 被二次放大，四根线全跑到画布外面去了
            let e = size * 0.38;
            let l = size * 0.22;
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let x = p.cx + sx * e;
                let y = p.cy + sy * e;
                c.line(x, y, x - sx * l, y, lw, col, alpha);
                c.line(x, y, x, y - sy * l, lw, col, alpha);
            }
        }
        Icon::Minimize => {
            c.line(p.x(-0.3), p.cy, p.x(0.3), p.cy, lw, col, alpha);
        }
        Icon::Close => {
            c.line(p.x(-0.26), p.y(-0.26), p.x(0.26), p.y(0.26), lw, col, alpha);
            c.line(p.x(0.26), p.y(-0.26), p.x(-0.26), p.y(0.26), lw, col, alpha);
        }
        Icon::Search => {
            c.circle_stroke(p.x(-0.09), p.y(-0.09), size * 0.29, lw, col, alpha);
            c.line(p.x(0.13), p.y(0.13), p.x(0.36), p.y(0.36), lw * 1.05, col, alpha);
        }
        Icon::Star | Icon::StarOn => {
            let r_out = size * 0.48;
            let r_in = r_out * 0.42;
            let mut pts = [(0.0f32, 0.0f32); 10];
            for (i, slot) in pts.iter_mut().enumerate() {
                let rr = if i % 2 == 0 { r_out } else { r_in };
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                *slot = (p.cx + a.cos() * rr, p.cy + a.sin() * rr);
            }
            if icon == Icon::StarOn {
                c.fill_shape(
                    crate::canvas::R::new(
                        p.cx - r_out - 1.0,
                        p.cy - r_out - 1.0,
                        r_out * 2.0 + 2.0,
                        r_out * 2.0 + 2.0,
                    ),
                    col,
                    alpha,
                    |px, py| point_in_poly(px, py, &pts),
                );
            } else {
                for i in 0..10 {
                    let a = pts[i];
                    let b = pts[(i + 1) % 10];
                    c.line(a.0, a.1, b.0, b.1, lw * 0.8, col, alpha);
                }
            }
        }
    }
}

fn point_in_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}
