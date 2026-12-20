//! 纯 Rust 软件光栅化画布：直接写 32 位 DIB 像素，再用 UpdateLayeredWindow 呈现
//! 支持抗锯齿圆角矩形、描边、线、圆、多边形、以及 GDI 文字（中文）。

use windows_sys::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{HBITMAP, HDC, HGDIOBJ};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GetTextExtentPoint32W,
    SelectObject, SetBkMode, SetTextColor, TextOutW, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, FW_BOLD,
    FW_NORMAL, OUT_TT_PRECIS, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow;

pub const ULW_ALPHA: u32 = 0x0000_0002;

#[derive(Clone, Copy, Debug)]
pub struct Col {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Col {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    pub const fn gray(v: u8) -> Self {
        Self { r: v, g: v, b: v }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
    pub fn shrink(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, (self.w - d * 2.0).max(0.0), (self.h - d * 2.0).max(0.0))
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    hdc: HDC,
    bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u8,
    /// 展示用缓冲：present 时把绘制结果预乘 alpha 后写到这里，绝不回写绘制缓冲，
    /// 否则重复 present 会把半透明像素一次次压暗。
    pm_hdc: HDC,
    pm_bmp: HBITMAP,
    pm_old: HGDIOBJ,
    pm_bits: *mut u8,
    font: HGDIOBJ,
    font_bold: HGDIOBJ,
    cur_font: HGDIOBJ,
    /// 不同字号的字体缓存：字号 + 是否粗体，避免量宽和绘制用到不同字体
    cache: Vec<(i32, bool, HGDIOBJ)>,
    init_px: i32,
}

impl Canvas {
    pub fn new(w: i32, h: i32, font_px: i32) -> Self {
        let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        let pm_hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        let mut c = Self {
            w: 0,
            h: 0,
            hdc,
            bmp: std::ptr::null_mut(),
            old_bmp: std::ptr::null_mut(),
            bits: std::ptr::null_mut(),
            pm_hdc,
            pm_bmp: std::ptr::null_mut(),
            pm_old: std::ptr::null_mut(),
            pm_bits: std::ptr::null_mut(),
            font: std::ptr::null_mut(),
            font_bold: std::ptr::null_mut(),
            cur_font: std::ptr::null_mut(),
            cache: Vec::new(),
            init_px: font_px,
        };
        c.font = make_font(font_px, FW_NORMAL as i32);
        c.font_bold = make_font(font_px, FW_BOLD as i32);
        unsafe {
            c.cur_font = SelectObject(c.hdc, c.font);
            SetBkMode(c.hdc, TRANSPARENT as i32);
        }
        c.resize(w, h);
        c
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        let w = w.max(1);
        let h = h.max(1);
        if w == self.w && h == self.h {
            return;
        }
        unsafe {
            if !self.bmp.is_null() {
                SelectObject(self.hdc, self.old_bmp);
                DeleteObject(self.bmp as HGDIOBJ);
                self.bmp = std::ptr::null_mut();
            }
            if !self.pm_bmp.is_null() {
                SelectObject(self.pm_hdc, self.pm_old);
                DeleteObject(self.pm_bmp as HGDIOBJ);
                self.pm_bmp = std::ptr::null_mut();
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // 自上而下
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(self.hdc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            self.old_bmp = SelectObject(self.hdc, bmp as HGDIOBJ);
            self.bmp = bmp;
            self.bits = bits as *mut u8;

            let mut pbits: *mut core::ffi::c_void = std::ptr::null_mut();
            let pbmp =
                CreateDIBSection(self.pm_hdc, &bmi, DIB_RGB_COLORS, &mut pbits, std::ptr::null_mut(), 0);
            self.pm_old = SelectObject(self.pm_hdc, pbmp as HGDIOBJ);
            self.pm_bmp = pbmp;
            self.pm_bits = pbits as *mut u8;
            self.w = w;
            self.h = h;
        }
    }

    #[inline]
    fn idx(&self, x: i32, y: i32) -> usize {
        ((y * self.w + x) * 4) as usize
    }

    /// 调试用：读某点的 alpha
    #[allow(dead_code)]
    pub fn alpha_at(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return 0;
        }
        unsafe { *self.bits.add(self.idx(x, y) + 3) }
    }

    /// 直接按 alpha（非预乘）写一个像素（目前只有调试/实验代码用得到）
    #[allow(dead_code)]
    pub fn put(&mut self, x: i32, y: i32, c: Col, a: f32) {
        self.blend(x, y, c, a);
    }

    pub fn clear(&mut self) {
        unsafe {
            std::ptr::write_bytes(self.bits, 0, (self.w as usize) * (self.h as usize) * 4);
        }
    }

    /// 直 alpha 混合（R,G,B,A 均非预乘）
    #[inline]
    fn blend(&mut self, x: i32, y: i32, c: Col, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let i = self.idx(x, y);
        unsafe {
            let b = self.bits;
            let sa = a.clamp(0.0, 1.0);
            let da = *b.add(i + 3) as f32 / 255.0;
            let oa = sa + da * (1.0 - sa);
            if oa <= 0.0001 {
                *b.add(i + 3) = 0;
                return;
            }
            // 除以 oa 只算一次倒数，三个通道都乘它（原来是三次除法，逐像素很贵）
            let inv = 1.0 / oa;
            let da_inv = da * (1.0 - sa) * inv;
            let sa_inv = sa * inv;
            *b.add(i) = ((c.b as f32 * sa_inv + *b.add(i) as f32 * da_inv).clamp(0.0, 255.0)) as u8;
            *b.add(i + 1) =
                ((c.g as f32 * sa_inv + *b.add(i + 1) as f32 * da_inv).clamp(0.0, 255.0)) as u8;
            *b.add(i + 2) =
                ((c.r as f32 * sa_inv + *b.add(i + 2) as f32 * da_inv).clamp(0.0, 255.0)) as u8;
            *b.add(i + 3) = (oa * 255.0) as u8;
        }
    }

    /// 实心矩形快速填充：整块像素都满覆盖时用，逐像素只做几次乘加，
    /// 不经过 fill_shape 的采样/闭包那一套（抽屉玻璃整块 62 万像素，走通用路径要 30ms）
    fn fill_solid(&mut self, r: R, c: Col, alpha: f32) {
        let sa = alpha.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let x0 = r.x.ceil() as i32;
        let x1 = r.right().floor() as i32;
        let y0 = r.y.ceil() as i32;
        let y1 = r.bottom().floor() as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (xa, xb) = (x0.max(0), x1.min(self.w));
        let (cb, cg, cr) = (c.b, c.g, c.r);
        let a8 = (sa * 255.0) as u8;
        for y in y0.max(0)..y1.min(self.h) {
            let mut i = self.idx(xa, y);
            for _ in xa..xb {
                unsafe {
                    let b = self.bits;
                    let dst_a = *b.add(i + 3);
                    if dst_a == 0 {
                        // 底下是全透明的：颜色原样写、alpha 直接用覆盖率
                        *b.add(i) = cb;
                        *b.add(i + 1) = cg;
                        *b.add(i + 2) = cr;
                        *b.add(i + 3) = a8;
                    } else {
                        let da = dst_a as f32 * (1.0 / 255.0);
                        let oa = sa + da * (1.0 - sa);
                        let inv = 1.0 / oa;
                        let sa_inv = sa * inv;
                        let da_inv = da * (1.0 - sa) * inv;
                        *b.add(i) = (cb as f32 * sa_inv + *b.add(i) as f32 * da_inv) as u8;
                        *b.add(i + 1) =
                            (cg as f32 * sa_inv + *b.add(i + 1) as f32 * da_inv) as u8;
                        *b.add(i + 2) =
                            (cr as f32 * sa_inv + *b.add(i + 2) as f32 * da_inv) as u8;
                        *b.add(i + 3) = (oa * 255.0) as u8;
                    }
                }
                i += 4;
            }
        }
    }

    /// 用 4x4 超采样填充任意形状
    pub fn fill_shape<F: Fn(f32, f32) -> bool>(&mut self, bbox: R, c: Col, alpha: f32, inside: F) {
        self.fill_shape_impl(bbox, c, alpha, false, inside);
    }

    /// convex = true 表示传入的形状是凸的（圆角方块、圆、线段胶囊、三角形）。
    /// 凸区域有个便宜性质：像素四个角都在内，整块像素就一定在内，
    /// 可以直接单次混合跳过 4×4 采样——大面积玻璃底/面板重绘能快一个数量级。
    fn fill_shape_impl<F: Fn(f32, f32) -> bool>(
        &mut self,
        bbox: R,
        c: Col,
        alpha: f32,
        convex: bool,
        inside: F,
    ) {
        let x0 = bbox.x.floor() as i32 - 1;
        let y0 = bbox.y.floor() as i32 - 1;
        let x1 = bbox.right().ceil() as i32 + 1;
        let y1 = bbox.bottom().ceil() as i32 + 1;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if x < 0 || y < 0 || x >= self.w || y >= self.h {
                    continue;
                }
                if convex
                    && inside(x as f32 + 0.02, y as f32 + 0.02)
                    && inside(x as f32 + 0.98, y as f32 + 0.02)
                    && inside(x as f32 + 0.02, y as f32 + 0.98)
                    && inside(x as f32 + 0.98, y as f32 + 0.98)
                {
                    self.blend(x, y, c, alpha);
                    continue;
                }
                let mut hits = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                        let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                        if inside(px, py) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    self.blend(x, y, c, alpha * hits as f32 / 16.0);
                }
            }
        }
    }

    /// 顶部竖向渐隐的高光（玻璃质感）。
    /// 以前是拿一个圆角矩形盖住上半段，结果它的下边缘在玻璃上留出一条横线，
    /// 跟每行淡底一起看就成了"网格"。这里改成逐行衰减：越往下 alpha 越低、到 span 归零，
    /// 只有顶部圆角处按形状内缩，整块没有边界。
    pub fn glow_top(&mut self, r: R, radius: f32, c: Col, a_top: f32, span: f32) {
        if span <= 0.0 || a_top <= 0.0 {
            return;
        }
        let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        let y_end = (r.y + span).min(r.bottom());
        let mut y = r.y.ceil() as i32;
        let y_end_i = y_end.floor() as i32;
        while y < y_end_i {
            let dy = y as f32 - r.y;
            let t = (dy / span).clamp(0.0, 1.0);
            // 二次衰减：上头亮一点，往下顺着就没有了
            let a = a_top * (1.0 - t) * (1.0 - t);
            if a > 0.002 {
                let inset = if dy < rad {
                    rad - (rad * rad - (rad - dy) * (rad - dy)).max(0.0).sqrt()
                } else {
                    0.0
                };
                self.fill_solid(
                    R::new(r.x + inset, y as f32, r.w - inset * 2.0, 1.0),
                    c,
                    a,
                );
            }
            y += 1;
        }
    }

    /// 圆角矩形在纵坐标 y（已落在矩形内）处的左右内缩量
    fn inset_at(r: R, rad: f32, y: f32) -> f32 {
        if rad <= 0.0 {
            return 0.0;
        }
        let d = (y - r.y).max(0.0).min((r.bottom() - y).max(0.0));
        if d >= rad {
            0.0
        } else {
            rad - (rad * rad - (rad - d) * (rad - d)).max(0.0).sqrt()
        }
    }

    /// 整数行 y 被圆角矩形覆盖的 x 区间（带亚像素内缩），完全在外则 None。
    /// 竖直方向取 4 个子采样平均内缩，圆角弧线上才不会出现台阶。
    fn row_span(r: R, rad: f32, y: i32) -> Option<(f32, f32)> {
        let y0 = (y as f32).max(r.y);
        let y1 = ((y + 1) as f32).min(r.bottom());
        let vy = y1 - y0;
        if vy <= 0.0 || r.w <= 0.0 {
            return None;
        }
        let mut inset = 0.0;
        for k in 0..4 {
            let yy = y0 + vy * (k as f32 + 0.5) * 0.25;
            inset += Self::inset_at(r, rad, yy) * 0.25;
        }
        let xa = r.x + inset;
        let xb = r.right() - inset;
        if xb <= xa {
            None
        } else {
            Some((xa, xb))
        }
    }

    /// 画一整行里的 [xa, xb)：中间满覆盖走 fill_solid 快速通道，
    /// 只有两端的半个像素按覆盖率混合。每个像素只会被混合一次。
    fn span_fill(&mut self, xa: f32, xb: f32, y: i32, c: Col, alpha: f32) {
        if alpha <= 0.002 || xb <= xa {
            return;
        }
        let ix0 = xa.ceil() as i32;
        let ix1 = xb.floor() as i32;
        if ix1 <= ix0 {
            // 不足一个整像素的窄条：逐像素按覆盖率画
            let mut x = xa.floor() as i32;
            let end = xb.ceil() as i32;
            while x < end {
                let cov = ((x as f32 + 1.0).min(xb) - (x as f32).max(xa)).clamp(0.0, 1.0);
                if cov > 0.002 {
                    self.blend(x, y, c, alpha * cov);
                }
                x += 1;
            }
            return;
        }
        self.fill_solid(
            R::new(ix0 as f32, y as f32, (ix1 - ix0) as f32, 1.0),
            c,
            alpha,
        );
        if xa < ix0 as f32 {
            let cov = (ix0 as f32 - xa).clamp(0.0, 1.0);
            self.blend(ix0 - 1, y, c, alpha * cov);
        }
        if xb > ix1 as f32 {
            let cov = (xb - ix1 as f32).clamp(0.0, 1.0);
            self.blend(ix1, y, c, alpha * cov);
        }
    }

    /// 圆角矩形填充。
    /// 【重要】以前是「中间横条 + 上下两条 + 四个圆角块」拼出来的，这些块在
    /// x=r.x+rad / right-rad、y=r.y+rad / bottom-rad 处互相重叠 1 像素，
    /// 同一像素被混合两次 → 每块圆角底上都会留下两条竖线两条横线，
    /// 一堆按钮、台标、卡片叠在一起看就是一张"网格"（半透明玻璃上尤其明显）。
    /// 现在改成逐行扫一遍：每行先算左右内缩，再一次性画满，绝不重复混合。
    pub fn fill_round_rect(&mut self, r: R, radius: f32, c: Col, alpha: f32) {
        let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        let y0 = r.y.floor() as i32;
        let y1 = r.bottom().ceil() as i32;
        for y in y0..y1 {
            if let Some((xa, xb)) = Self::row_span(r, rad, y) {
                let vy = ((y + 1) as f32).min(r.bottom()) - (y as f32).max(r.y);
                self.span_fill(xa, xb, y, c, alpha * vy.clamp(0.0, 1.0));
            }
        }
    }

    /// 把圆角矩形之外的像素按覆盖率衰减 alpha（分层窗口专用）。
    /// 内容（列表行、滚动条等）画满整块画布时会溢出到圆角外面，看起来那四个角还是直角，
    /// 画完统一在这里削一刀，四个角就干净了。只处理四个角的小方块，开销可忽略。
    pub fn clip_round(&mut self, r: R, radius: f32) {
        let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        if rad <= 0.5 {
            return;
        }
        let rr = rad.ceil() as i32 + 2;
        let corners = [
            (r.x as i32, r.y as i32),
            (r.right() as i32 - rr, r.y as i32),
            (r.x as i32, r.bottom() as i32 - rr),
            (r.right() as i32 - rr, r.bottom() as i32 - rr),
        ];
        for (cx, cy) in corners {
            for y in cy..(cy + rr) {
                for x in cx..(cx + rr) {
                    if x < 0 || y < 0 || x >= self.w || y >= self.h {
                        continue;
                    }
                    let mut hits = 0u32;
                    for sy in 0..4 {
                        for sx in 0..4 {
                            let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                            let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                            if round_rect_inside(px, py, r, rad) {
                                hits += 1;
                            }
                        }
                    }
                    if hits >= 16 {
                        continue;
                    }
                    let cov = hits as f32 / 16.0;
                    let i = self.idx(x, y);
                    unsafe {
                        let a = *self.bits.add(i + 3) as f32 * cov;
                        *self.bits.add(i + 3) = a.round() as u8;
                    }
                }
            }
        }
    }

    pub fn stroke_round_rect(&mut self, r: R, radius: f32, width: f32, c: Col, alpha: f32) {
        self.band_round_rect(r, radius, width * 0.5, c, alpha);
    }

    /// 沿圆角矩形边界画一条带宽 2*half 的「环」：四条直边是满覆盖矩形，直接快速填充；
    /// 只有四个圆角小方块需要超采样。1px 描边、投影环全都走这里。
    ///
    /// 同样因为「直边带 + 圆角块」互相重叠 1 像素，环形描边在四个切点处会被混两次，
    /// 放大看就是描边上多了四个小亮点（也就是"方框角"）。现在改成按行取
    /// 「外圆角矩形区间减去内圆角矩形区间」，一段行内只混合一次。
    fn band_round_rect(&mut self, r: R, radius: f32, half: f32, c: Col, alpha: f32) {
        let half = half.max(0.5);
        let w = half * 2.0;
        let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        let mut ox = r.x - half;
        let mut oy = r.y - half;
        let mut ow = r.w + w;
        let mut oh = r.h + w;
        if (w - 1.0).abs() < 0.3 {
            // 1 物理像素描边必须正好占满一整列 / 一整行。控件的坐标是浮点的，
            // 环带要是跨在两条像素中间，左右两边会各占 2 列（各 50%~70% 覆盖）、
            // 上下两边只占 1 行，看上去就是"竖边粗、横边细"。这里把外框对齐到
            // 整数像素格，四边的粗细才真正一样。
            let sx = ox.round();
            let sy = oy.round();
            let ex = (ox + ow).round();
            let ey = (oy + oh).round();
            ox = sx;
            oy = sy;
            ow = (ex - sx).max(1.0);
            oh = (ey - sy).max(1.0);
        }
        let outer = R::new(ox, oy, ow, oh);
        let rad_o = rad + half;
        let inner = R::new(
            ox + w,
            oy + w,
            (ow - w * 2.0).max(0.0),
            (oh - w * 2.0).max(0.0),
        );
        let rad_i = (rad_o - w).max(0.0);
        let has_inner = inner.w > 0.6 && inner.h > 0.6;
        let y0 = outer.y.floor() as i32;
        let y1 = outer.bottom().ceil() as i32;
        for y in y0..y1 {
            let Some((oa, ob)) = Self::row_span(outer, rad_o, y) else {
                continue;
            };
            let vy = ((y + 1) as f32).min(outer.bottom()) - (y as f32).max(outer.y);
            let a = alpha * vy.clamp(0.0, 1.0);
            let hole = if has_inner {
                Self::row_span(inner, rad_i, y)
            } else {
                None
            };
            match hole {
                Some((ia, ib)) => {
                    if ia > oa {
                        self.span_fill(oa, ia, y, c, a);
                    }
                    if ob > ib {
                        self.span_fill(ib, ob, y, c, a);
                    }
                }
                None => self.span_fill(oa, ob, y, c, a),
            }
        }
    }

    /// 一圈圈往外的柔和投影：每圈只画「边带」，不整块盖一遍。
    /// 以前是 4 个整块圆角矩形叠加，抽屉那么大（570×1086 物理像素）光画阴影
    /// 就要几百万次混合，开抽屉要等 70ms；只画边带之后同样效果，成本只剩周长那一圈。
    pub fn shadow_round_rect(
        &mut self,
        r: R,
        radius: f32,
        rings: i32,
        grow: f32,
        alpha: f32,
    ) {
        for i in (1..=rings).rev() {
            let g = i as f32 * grow;
            let band = R::new(r.x - g, r.y - g, r.w + g * 2.0, r.h + g * 2.0);
            let rad = (radius + g).max(0.0);
            self.band_round_rect(band, rad, grow * 0.5 + 0.5, Col::gray(0), alpha);
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Col, alpha: f32) {
        let half = (width * 0.5).max(0.5);
        let bbox = R::new(
            x0.min(x1) - half - 1.0,
            y0.min(y1) - half - 1.0,
            (x0 - x1).abs() + half * 2.0 + 2.0,
            (y0 - y1).abs() + half * 2.0 + 2.0,
        );
        self.fill_shape_impl(bbox, c, alpha, true, |px, py| seg_dist(px, py, x0, y0, x1, y1) <= half);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Col, alpha: f32) {
        self.fill_shape_impl(
            R::new(cx - r - 1.0, cy - r - 1.0, r * 2.0 + 2.0, r * 2.0 + 2.0),
            c,
            alpha,
            true,
            |px, py| (px - cx).hypot(py - cy) <= r,
        );
    }

    pub fn circle_stroke(&mut self, cx: f32, cy: f32, r: f32, w: f32, c: Col, alpha: f32) {
        let half = (w * 0.5).max(0.5);
        self.fill_shape(
            R::new(cx - r - w - 1.0, cy - r - w - 1.0, r * 2.0 + w * 2.0 + 2.0, r * 2.0 + w * 2.0 + 2.0),
            c,
            alpha,
            |px, py| ((px - cx).hypot(py - cy) - r).abs() <= half,
        );
    }

    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, w: f32, c: Col, alpha: f32) {
        let steps = (((a1 - a0).abs() * r) / 3.0).ceil().max(4.0) as i32;
        let mut prev = (cx + r * a0.cos(), cy + r * a0.sin());
        for i in 1..=steps {
            let a = a0 + (a1 - a0) * (i as f32) / (steps as f32);
            let p = (cx + r * a.cos(), cy + r * a.sin());
            self.line(prev.0, prev.1, p.0, p.1, w, c, alpha);
            prev = p;
        }
    }

    pub fn tri(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), c: Col, alpha: f32) {
        let bbox = R::new(
            p0.0.min(p1.0).min(p2.0) - 1.0,
            p0.1.min(p1.1).min(p2.1) - 1.0,
            (p0.0.max(p1.0).max(p2.0) - p0.0.min(p1.0).min(p2.0)) + 2.0,
            (p0.1.max(p1.1).max(p2.1) - p0.1.min(p1.1).min(p2.1)) + 2.0,
        );
        self.fill_shape_impl(bbox, c, alpha, true, |px, py| {
            let d1 = sign(px, py, p0, p1);
            let d2 = sign(px, py, p1, p2);
            let d3 = sign(px, py, p2, p0);
            let neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
            let pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
            !(neg && pos)
        });
    }

    /// GDI 文字（中文由系统字体渲染）。y 为文字顶部
    pub fn text(&mut self, x: f32, y: f32, s: &str, px: i32, c: Col, bold: bool) -> f32 {
        self.text_ex(x, y, s, px, c, bold, 1.0)
    }

    /// 带整体透明度的文字：透明玻璃上用，字才不会有「贴上去的实心块」感
    pub fn text_ex(&mut self, x: f32, y: f32, s: &str, px: i32, c: Col, bold: bool, alpha: f32) -> f32 {
        let font = self.font_for(px, bold);
        let (w, h) = self.text_size(s, px, bold);
        let a8 = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        // GDI 画字只改 RGB、不动 alpha 通道，先记下这块颜色，画完把笔画处 alpha 补满，
        // 否则字会被下面的半透明底色稀释，看上去发灰发糊。
        let (x0, y0) = (x.round() as i32, y.round() as i32);
        let (bw, bh) = (w.ceil() as i32 + 2, h.ceil() as i32 + 2);
        let mut before: Vec<u8> = Vec::new();
        if bw > 0 && bh > 0 {
            before.resize((bw * bh * 4) as usize, 0);
            unsafe {
                for row in 0..bh {
                    for col in 0..bw {
                        let px_x = x0 + col;
                        let px_y = y0 + row;
                        if px_x < 0 || px_y < 0 || px_x >= self.w || px_y >= self.h {
                            continue;
                        }
                        let i = self.idx(px_x, px_y);
                        let j = ((row * bw + col) * 4) as usize;
                        for k in 0..4 {
                            before[j + k] = *self.bits.add(i + k);
                        }
                    }
                }
            }
        }
        unsafe {
            SelectObject(self.hdc, font);
            SetTextColor(self.hdc, rgb(c));
            let wide: Vec<u16> = s.encode_utf16().collect();
            TextOutW(self.hdc, x0, y0, wide.as_ptr(), wide.len() as i32);
            for row in 0..bh {
                for col in 0..bw {
                    let px_x = x0 + col;
                    let px_y = y0 + row;
                    if px_x < 0 || px_y < 0 || px_x >= self.w || px_y >= self.h {
                        continue;
                    }
                    let i = self.idx(px_x, px_y);
                    let j = ((row * bw + col) * 4) as usize;
                    let changed = (0..3).any(|k| *self.bits.add(i + k) != before[j + k]);
                    if changed {
                        // 笔画：alpha 补到目标不透明度，字才不会被下面的半透明底色稀释
                        *self.bits.add(i + 3) = a8;
                    } else {
                        // 非笔画：GDI 可能顺手把 alpha 清零，恢复成绘制前的值
                        *self.bits.add(i + 3) = before[j + 3];
                    }
                }
            }
        }
        w
    }

    #[allow(dead_code)]
    pub fn text_center(&mut self, r: R, s: &str, px: i32, c: Col, bold: bool) {
        let (w, h) = self.text_size(s, px, bold);
        self.text(r.cx() - w * 0.5, r.cy() - h * 0.5, s, px, c, bold);
    }

    pub fn text_left_center(&mut self, x: f32, cy: f32, s: &str, px: i32, c: Col, bold: bool) {
        let (_, h) = self.text_size(s, px, bold);
        self.text(x, cy - h * 0.5, s, px, c, bold);
    }

    pub fn text_center_a(&mut self, r: R, s: &str, px: i32, c: Col, bold: bool, alpha: f32) {
        let (w, h) = self.text_size(s, px, bold);
        self.text_ex(r.cx() - w * 0.5, r.cy() - h * 0.5, s, px, c, bold, alpha);
    }

    pub fn text_left_center_a(
        &mut self,
        x: f32,
        cy: f32,
        s: &str,
        px: i32,
        c: Col,
        bold: bool,
        alpha: f32,
    ) {
        let (_, h) = self.text_size(s, px, bold);
        self.text_ex(x, cy - h * 0.5, s, px, c, bold, alpha);
    }

    pub fn text_size(&mut self, s: &str, px: i32, bold: bool) -> (f32, f32) {
        let font = self.font_for(px, bold);
        unsafe {
            SelectObject(self.hdc, font);
            let mut sz: SIZE = std::mem::zeroed();
            let wide: Vec<u16> = s.encode_utf16().collect();
            GetTextExtentPoint32W(self.hdc, wide.as_ptr(), wide.len() as i32, &mut sz);
            (sz.cx as f32, sz.cy as f32)
        }
    }

    /// 取指定字号的字体（带缓存），保证量宽和绘制用的是同一个字体
    fn font_for(&mut self, px: i32, bold: bool) -> HGDIOBJ {
        let px = px.max(6);
        if bold && px == self.init_px {
            return self.font_bold;
        }
        if !bold && px == self.init_px {
            return self.font;
        }
        if let Some((_, _, f)) = self.cache.iter().find(|(p, b, _)| *p == px && *b == bold) {
            return *f;
        }
        let f = make_font(px, if bold { FW_BOLD as i32 } else { FW_NORMAL as i32 });
        self.cache.push((px, bold, f));
        f
    }

    /// 转预乘 alpha 并提交到分层窗口
    pub fn present(&mut self, hwnd: isize, x: i32, y: i32) {
        let hwnd: HWND = hwnd as isize as HWND;
        // 预乘结果写进展示缓冲，绘制缓冲保持非预乘，重复调用结果不变
        let n = (self.w as usize) * (self.h as usize) * 4;
        unsafe {
            let src = self.bits;
            let dst = self.pm_bits;
            for i in (0..n).step_by(4) {
                let a = *src.add(i + 3) as u32;
                if a == 0 {
                    *dst.add(i) = 0;
                    *dst.add(i + 1) = 0;
                    *dst.add(i + 2) = 0;
                    *dst.add(i + 3) = 0;
                    continue;
                }
                if a == 255 {
                    *dst.add(i) = *src.add(i);
                    *dst.add(i + 1) = *src.add(i + 1);
                    *dst.add(i + 2) = *src.add(i + 2);
                } else {
                    for k in 0..3 {
                        let v = *src.add(i + k) as u32;
                        *dst.add(i + k) = ((v * a) / 255) as u8;
                    }
                }
                *dst.add(i + 3) = a as u8;
            }
        }
        unsafe {
            let screen = CreateCompatibleDC(std::ptr::null_mut());
            let blend = BLENDFUNC {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1, // AC_SRC_ALPHA
            };
            let pt_dst = POINT { x, y };
            let size = SIZE { cx: self.w, cy: self.h };
            let pt_src = POINT { x: 0, y: 0 };
            UpdateLayeredWindow(
                hwnd,
                screen,
                &pt_dst,
                &size,
                self.pm_hdc,
                &pt_src,
                0,
                &blend as *const BLENDFUNC as *const _,
                ULW_ALPHA,
            );
            DeleteDC(screen);
        }
    }
}

#[repr(C)]
#[allow(non_snake_case)]
struct BLENDFUNC {
    BlendOp: u8,
    BlendFlags: u8,
    SourceConstantAlpha: u8,
    AlphaFormat: u8,
}

fn rgb(c: Col) -> COLORREF {
    (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16)
}

fn make_font(px: i32, weight: i32) -> HGDIOBJ {
    let face: Vec<u16> = "Microsoft YaHei\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            DEFAULT_PITCH as u32,
            face.as_ptr(),
        )
    }
}

fn sign(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    (px - b.0) * (a.1 - b.1) - (a.0 - b.0) * (py - b.1)
}

fn seg_dist(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let l2 = dx * dx + dy * dy;
    if l2 <= 0.0001 {
        return (px - x0).hypot(py - y0);
    }
    let t = (((px - x0) * dx + (py - y0) * dy) / l2).clamp(0.0, 1.0);
    let qx = x0 + t * dx;
    let qy = y0 + t * dy;
    (px - qx).hypot(py - qy)
}

fn round_rect_sdf(px: f32, py: f32, r: R, rad: f32) -> f32 {
    let hw = r.w * 0.5;
    let hh = r.h * 0.5;
    let dx = (px - r.cx()).abs() - (hw - rad);
    let dy = (py - r.cy()).abs() - (hh - rad);
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - rad
}

fn round_rect_inside(px: f32, py: f32, r: R, rad: f32) -> bool {
    round_rect_sdf(px, py, r, rad) <= 0.0
}
