//! 左侧竖抽屉：透明玻璃的频道列表。
//!
//! 独立的分层窗口，贴在视频窗口左边缘，从顶部延伸到控制条上方；
//! 内容按参考图的排版：「频道」标题 + 搜索框 + 圆形关闭 → 频道行（台标 + 台名 + 星标）。
//! 央视和卫视合在同一个列表里，收藏的频道置顶。
//! 用独立窗口而不是把控制条窗口撑大，是因为分层窗口的透明像素依然吃鼠标，
//! 撑大会挡死网页上的点击和双击。

use crate::bar::{ch_key, GOLD};
use crate::bridge::PlayerState;
use crate::canvas::{Canvas, Col, R};
use crate::config::Config;
use crate::icons::{self, Icon};

/// 抽屉宽度（逻辑像素）
pub const SIDE_W: f32 = 320.0;

/// 玻璃底的不透明度：要能看清下面的画面，又不能糊掉文字
const GLASS_A: f32 = 0.34;

/// 暖白（流金主题里的正文色）
const WARM: Col = Col::new(255, 245, 226);

#[derive(Clone, Debug)]
pub enum SideAct {
    Close,
    /// 切换页签：false = 全部频道，true = 收藏
    Tab(bool),
    /// 点搜索框：进入输入状态
    Search,
    /// 清空已输入的关键字
    ClearSearch,
    /// 切换某台收藏
    Fav(String),
    /// 切台
    Ch(String),
}

pub struct Sidebar {
    pub canvas: Canvas,
    pub open: bool,
    pub scale: f32,
    /// 当前页签：0 = 频道，1 = 收藏
    pub tab: u8,
    /// 搜索关键字
    pub query: String,
    /// 搜索框是否处于输入状态（键盘钩子据此吃按键）
    pub focus: bool,
    rows: Vec<(R, SideAct)>,
    hover: Option<usize>,
    pub scroll: usize,
    total: usize,
    visible: usize,
    /// 打开抽屉时想定位到的台（paint 里按真实几何落成 scroll）
    pending_focus: Option<String>,
    /// 当前正在播的那一台在抽屉里的显示名（主循环按站点索引算好塞进来）
    pub cur_label: Option<String>,
    /// 输入法正在拼、还没确定的拼音串（画在搜索框里，跟着输入走）
    pub comp: String,
    /// 搜索框在抽屉画布里的矩形（画完记下来，主循环据此把输入法宿主贴上去）
    pub search_rect: Option<R>,
}

impl Sidebar {
    pub fn new(scale: f32) -> Self {
        let s = scale.max(1.0);
        Self {
            canvas: Canvas::new((SIDE_W * s) as i32, (480.0 * s) as i32, (14.0 * s) as i32),
            open: false,
            scale,
            tab: 0,
            query: String::new(),
            focus: false,
            rows: Vec::new(),
            hover: None,
            scroll: 0,
            total: 0,
            visible: 0,
            pending_focus: None,
            cur_label: None,
            comp: String::new(),
            search_rect: None,
        }
    }

    fn px(&self, v: f32) -> f32 {
        v * self.scale
    }

    pub fn set_scale(&mut self, s: f32) {
        if (s - self.scale).abs() > 0.01 && s > 0.0 {
            self.scale = s;
        }
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.scroll = 0;
        self.hover = None;
        self.focus = false;
        self.query.clear();
        self.open
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hover = None;
        self.focus = false;
    }

    /// 抽屉打开时定位到正在播的那个台：把它的行滚到可视区里
    /// （尽量放在中间，靠边时自动贴边）
    /// 只是记一个愿望，真正的滚动量在 paint 里按当时的真实可见条数算 ——
    /// 第一次打开时 visible 还是 0（没量过），在这儿算会把行直接贴到顶部
    pub fn focus_on(&mut self, label: &str, _cfg: &Config) {
        if label.trim().is_empty() {
            return;
        }
        self.pending_focus = Some(label.to_string());
    }

    /// 整串替换搜索关键字（输入法宿主报回来的文字，可能一次是一串汉字）
    pub fn set_query(&mut self, q: &str) {
        if self.query != q {
            self.query = q.to_string();
            self.scroll = 0;
            self.hover = None;
        }
    }

    /// 切页签：回到顶部，清掉悬停
    pub fn set_tab(&mut self, fav: bool) {        let t = if fav { 1 } else { 0 };
        if self.tab != t {
            self.tab = t;
            self.scroll = 0;
            self.hover = None;
        }
    }

    pub fn push_char(&mut self, c: char) {
        if self.query.chars().count() >= 16 {
            return;
        }
        self.query.push(c);
        self.scroll = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.scroll = 0;
    }

    /// 过滤后的频道：收藏页只留收藏项；频道页保持原顺序（收藏不再置顶，收藏的台只进收藏页）
    fn items(&self, cfg: &Config) -> Vec<(String, String, bool)> {
        let q = self.query.trim().to_lowercase();
        let fav_only = self.tab == 1;
        let mut out: Vec<(String, String, bool)> = Vec::new();
        for c in cfg.flat_channels() {
            if !q.is_empty() && !matches(&c.label, &q) {
                continue;
            }
            let f = cfg.is_fav(&c.label);
            if fav_only && !f {
                continue;
            }
            out.push((c.label.clone(), c.target.clone(), f));
        }
        if fav_only {
            // 收藏页按收藏顺序排，最近收藏的在前
            out.sort_by_key(|(label, _, _)| {
                cfg.fav.iter().position(|x| x == label).unwrap_or(999)
            });
        }
        out
    }

    /// 全部频道数（不受搜索影响），给页签上的数字用
    fn all_count(cfg: &Config) -> usize {
        cfg.flat_channels().len()
    }

    pub fn paint(&mut self, cfg: &Config, st: &PlayerState) {
        let (cw, ch) = (self.canvas.w as f32, self.canvas.h as f32);
        self.canvas.clear();
        let pad = self.px(14.0);
        let body = R::new(0.0, 0.0, cw, ch);

        // 外阴影 + 玻璃底
        self.canvas.shadow_round_rect(
            body,
            self.px(24.0),
            4,
            self.px(1.5),
            0.025,
        );
        // 流金玻璃：高透明，暖棕金底 + 上半段一层金光，靠金色描边和暖白字撑住可读性。
        // 金光做逐行衰减（不是盖一个圆角矩形），否则它的下沿会在抽屉上留一条横线。
        self.canvas
            .fill_round_rect(body, self.px(24.0), Col::new(32, 24, 11), GLASS_A);
        self.canvas
            .glow_top(body, self.px(24.0), Col::new(255, 206, 122), 0.06, ch * 0.45);
        // 外圈描边跟控制条统一：1 物理像素细金线，四边等粗
        self.canvas.stroke_round_rect(
            body.shrink(0.5),
            self.px(24.0),
            1.0,
            GOLD,
            0.40,
        );

        self.rows.clear();
        let font = self.px(13.0).round() as i32;
        let small = self.px(12.0).round() as i32;
        let title_font = self.px(16.0).round() as i32;

        // 顶行：标题 + 搜索框 + 圆形关闭，全部在同一行（和参考图一致）
        let top_y = self.px(12.0);
        let top_h = self.px(36.0);
        let d = self.px(30.0);

        self.canvas.text_left_center_a(
            pad,
            top_y + top_h * 0.5,
            "频道",
            title_font,
            GOLD,
            true,
            1.0,
        );

        let cr = R::new(cw - pad - d, top_y + (top_h - d) * 0.5, d, d);
        let hov = self.hover == Some(self.rows.len());
        self.canvas
            .fill_round_rect(cr, d * 0.5, GOLD, if hov { 0.20 } else { 0.07 });
        self.canvas.stroke_round_rect(
            cr.shrink(self.px(0.5)),
            d * 0.5,
            self.px(1.0),
            GOLD,
            0.38,
        );
        let cr_icon = self.px(11.0);
        icons::draw(
            &mut self.canvas,
            Icon::Close,
            cr.cx(),
            cr.cy(),
            cr_icon,
            WARM,
            0.95,
        );
        self.rows.push((cr, SideAct::Close));

        // 搜索框（夹在标题和关闭按钮中间）
        let sx = pad + self.px(46.0);
        let sr = R::new(sx, top_y, cw - pad - d - self.px(8.0) - sx, top_h);
        self.search_rect = Some(sr);
        let s_hov = self.hover == Some(self.rows.len());
        self.canvas.fill_round_rect(
            sr,
            sr.h * 0.5,
            if self.focus { GOLD } else { Col::new(255, 236, 196) },
            if self.focus {
                0.14
            } else if s_hov {
                0.10
            } else {
                0.06
            },
        );
        self.canvas.stroke_round_rect(
            sr.shrink(self.px(0.5)),
            sr.h * 0.5,
            self.px(1.0),
            GOLD,
            if self.focus { 0.60 } else { 0.26 },
        );
        let (mag_x, mag_s) = (sr.x + self.px(16.0), self.px(12.0));
        icons::draw(
            &mut self.canvas,
            Icon::Search,
            mag_x,
            sr.cy(),
            mag_s,
            WARM,
            0.75,
        );
        let tx = sr.x + self.px(30.0);
        // 注意：判断"有没有内容"要把正在拼的组字串算进去，
        // 否则一打拼音 query 还是空的，框里退回占位提示，看着就是输入无效。
        if self.query.is_empty() && self.comp.is_empty() {
            self.canvas.text_left_center_a(
                tx,
                sr.cy(),
                "搜索频道",
                small,
                WARM,
                false,
                0.48,
            );
        } else {
            // 已确定的文字 + 输入法正在拼的拼音（拼音用淡金色、下面加一条细线，
            // 跟系统输入框里的「下划线组字」一个观感 —— 字是画在我们自己的框里的，
            // 因为那个隐形 EDIT 只是输入法宿主，它自己画不出来）
            let shown = format!("{}{}", self.query, self.comp);
            self.canvas.text_left_center_a(
                tx,
                sr.cy(),
                &shown,
                small,
                WARM,
                false,
                1.0,
            );
            let qw = self.canvas.text_size(&self.query, small, false).0;
            let cw2 = self.canvas.text_size(&self.comp, small, false).0;
            if !self.comp.is_empty() {
                // 组字串下面一条金线，位置和系统输入框一致
                let uy = sr.cy() + small as f32 * 0.54;
                self.canvas.line(
                    tx + qw,
                    uy,
                    tx + qw + cw2,
                    uy,
                    self.px(1.0),
                    GOLD,
                    0.85,
                );
            }
            if self.focus {
                // 光标竖线：贴在已输入内容后面
                let cx = tx + qw + cw2 + self.px(1.0);
                let ch = small as f32 * 0.7;
                self.canvas.line(
                    cx,
                    sr.cy() - ch * 0.5,
                    cx,
                    sr.cy() + ch * 0.5,
                    self.px(1.6),
                    GOLD,
                    0.85,
                );
            }
            // 清空
            let cd = self.px(20.0);
            let cbr = R::new(sr.right() - self.px(9.0) - cd, sr.cy() - cd * 0.5, cd, cd);
            let c_hov = self.hover == Some(self.rows.len());
            self.canvas
                .fill_round_rect(cbr, cd * 0.5, GOLD, if c_hov { 0.24 } else { 0.12 });
            let cs = self.px(8.0);
            icons::draw(
                &mut self.canvas,
                Icon::Close,
                cbr.cx(),
                cbr.cy(),
                cs,
                WARM,
                0.9,
            );
            self.rows.push((cbr, SideAct::ClearSearch));
        }
        self.rows.push((sr, SideAct::Search));

        // 页签：两张等宽卡片「频道 N」「收藏 M」，和参考图一样并排放
        let tab_y = top_y + top_h + self.px(10.0);
        let tab_h = self.px(50.0);
        let tab_gap = self.px(8.0);
        let tab_w = (cw - pad * 2.0 - tab_gap) * 0.5;
        let n_all = Self::all_count(cfg);
        let n_fav = cfg.fav.len();
        let tab_base = self.rows.len();
        for (i, (name, cnt, icon, is_fav)) in [
            ("频道", n_all, Icon::List, false),
            ("收藏", n_fav, Icon::StarOn, true),
        ]
        .into_iter()
        .enumerate()
        {
            let tr = R::new(
                pad + i as f32 * (tab_w + tab_gap),
                tab_y,
                tab_w,
                tab_h,
            );
            let on = (self.tab == 1) == is_fav;
            let th = self.hover == Some(tab_base + i);
            self.canvas.fill_round_rect(
                tr,
                self.px(14.0),
                if on { GOLD } else { Col::new(255, 236, 196) },
                if on {
                    0.20
                } else if th {
                    0.12
                } else {
                    0.06
                },
            );
            if on {
                self.canvas.stroke_round_rect(
                    tr.shrink(self.px(0.5)),
                    self.px(14.0),
                    self.px(1.0),
                    GOLD,
                    0.55,
                );
            }
            // 图标 + 名称作为一个整体水平居中，数量在下面单独居中：
            // 之前是从卡片左侧固定 42px 起排，卡片一宽文字就偏左，看着不齐
            let ic = self.px(17.0);
            let gap = self.px(6.0);
            let (tw, _) = self.canvas.text_size(name, font, on);
            let group = ic + gap + tw;
            let gx = tr.cx() - group * 0.5;
            let name_y = tr.cy() - self.px(8.0);
            icons::draw(
                &mut self.canvas,
                icon,
                gx + ic * 0.5,
                name_y,
                ic,
                if is_fav { GOLD } else { WARM },
                if on { 1.0 } else { 0.85 },
            );
            self.canvas.text_left_center_a(
                gx + ic + gap,
                name_y,
                name,
                font,
                if on { GOLD } else { WARM },
                on,
                if on { 1.0 } else { 0.92 },
            );
            let cs = self.px(11.0).round() as i32;
            let (cw_cnt, _) = self.canvas.text_size(&cnt.to_string(), cs, false);
            self.canvas.text_left_center_a(
                tr.cx() - cw_cnt * 0.5,
                tr.cy() + self.px(9.0),
                &cnt.to_string(),
                cs,
                if on { GOLD } else { WARM },
                false,
                if on { 0.72 } else { 0.60 },
            );
            self.rows.push((tr, SideAct::Tab(is_fav)));
        }

        // 分隔线
        let line_y = tab_y + tab_h + self.px(10.0);
        self.canvas.line(
            pad,
            line_y,
            cw - pad,
            line_y,
            self.px(1.0),
            Col::gray(255),
            0.09,
        );

        // 频道列表：底部提示删掉了，列表多占一条边距
        let list_top = line_y + self.px(8.0);
        let list_bottom = ch - self.px(10.0);
        let item_h = self.px(48.0);
        let gap = self.px(5.0);
        let step = item_h + gap;
        let visible = (((list_bottom - list_top + gap) / step).floor() as i32).max(1) as usize;

        let items = self.items(cfg);
        self.total = items.len();
        self.visible = visible;
        // 打开抽屉时定位到正在播的那台：按真实可见条数把它放到中间
        if let Some(want) = self.pending_focus.take() {
            let how = compact(&want);
            if let Some(pos) = items
                .iter()
                .position(|(l, _, _)| l == &want)
                .or_else(|| items.iter().position(|(_, t, _)| compact(t) == how))
                .or_else(|| items.iter().position(|(l, _, _)| ch_key(l) == ch_key(&want)))
            {
                self.scroll = pos
                    .saturating_sub(visible / 2)
                    .min(items.len().saturating_sub(visible));
            }
        }
        let max_scroll = items.len().saturating_sub(visible);
        if self.scroll > max_scroll {
            self.scroll = max_scroll;
        }

        let item_x = pad;
        let item_w = cw - pad * 2.0 - self.px(8.0);
        // 选中哪一行：先按站点原始台名（target 就是站点上那一行的原文）精确比，
        // 再按我们自己记下的台名比，最后才退到宽松的 ch_key。
        // 只用 ch_key 会把「同一台号的不同线路」一起点亮 —— CCTV-16 高清 / CCTV-16 4K
        // 都截成 CCTV16，CGTN 英语/法语/俄语… 都截成 CGTN，单击一个全亮。
        let rawk = compact(&st.site_channel);
        let has_raw = !rawk.is_empty() && items.iter().any(|(_, t, _)| compact(t) == rawk);
        let exact = self
            .cur_label
            .clone()
            .unwrap_or_default()
            .trim()
            .to_string();
        let exact = if exact.is_empty() {
            st.channel.trim().to_string()
        } else {
            exact
        };
        let has_exact = !exact.is_empty() && items.iter().any(|(l, _, _)| l == &exact);
        // 刚启动还没切过台时 state.channel 是空的，这时退而用网页报上来的当前台
        let cur = ch_key(if st.channel.trim().is_empty() {
            &st.site_channel
        } else {
            &st.channel
        });
        let badge = self.px(34.0);
        let badge_font = self.px(14.0).round() as i32;
        let badge_font2 = self.px(11.0).round() as i32;

        for (i, (label, target, is_fav)) in items.iter().enumerate().skip(self.scroll).take(visible)
        {
            let ly = list_top + (i - self.scroll) as f32 * step;
            let r = R::new(item_x, ly, item_w, item_h);
            let i_star = self.rows.len();
            let i_row = i_star + 1;
            let hov = self.hover == Some(i_star) || self.hover == Some(i_row);
            let sel = if has_raw {
                compact(target) == rawk
            } else if has_exact {
                label == &exact
            } else {
                cur == ch_key(label)
            };
            // 常态不再给整行铺淡底：48 高 + 5 间隙的一格格淡色圆角块叠在
            // 半透明玻璃上，看着就是一层"网格"。只在悬停/选中时出底。
            if sel || hov {
                self.canvas.fill_round_rect(
                    r,
                    self.px(12.0),
                    if sel { GOLD } else { Col::new(255, 236, 196) },
                    if sel { 0.26 } else { 0.11 },
                );
            }
            if sel {
                self.canvas.stroke_round_rect(
                    r.shrink(self.px(0.5)),
                    self.px(12.0),
                    self.px(1.0),
                    GOLD,
                    0.55,
                );
            }

            // 台标：圆角色块 + 简称
            let br = R::new(r.x + self.px(9.0), r.cy() - badge * 0.5, badge, badge);
            self.canvas
                .fill_round_rect(br, self.px(10.0), badge_col(label), 0.85);
            let short = badge_text(label);
            let bf = if short.chars().count() > 1 {
                badge_font2
            } else {
                badge_font
            };
            self.canvas
                .text_center_a(br, &short, bf, Col::new(255, 250, 240), true, 0.96);

            // 台名
            self.canvas.text_left_center_a(
                r.x + self.px(9.0) + badge + self.px(12.0),
                r.cy(),
                label,
                font,
                if sel { GOLD } else { WARM },
                sel,
                if sel { 1.0 } else { 0.92 },
            );

            // 星标（只在这一小块响应点击，点行其它地方是切台）
            let sr_star = R::new(r.right() - self.px(42.0), r.y, self.px(34.0), r.h);
            let star_col = if *is_fav { GOLD } else { WARM };
            let star_sz = self.px(15.0);
            icons::draw(
                &mut self.canvas,
                if *is_fav { Icon::StarOn } else { Icon::Star },
                sr_star.cx(),
                sr_star.cy(),
                star_sz,
                star_col,
                if *is_fav { 1.0 } else { 0.38 },
            );
            self.rows.push((sr_star, SideAct::Fav(label.clone())));
            self.rows.push((r, SideAct::Ch(label.clone())));
        }

        if items.is_empty() {
            let (t1, t2) = if self.tab == 1 {
                if self.query.is_empty() {
                    ("还没有收藏的频道", "在「频道」页点右侧的星标就能收藏")
                } else {
                    ("收藏里没有匹配的频道", "换个关键字试试")
                }
            } else if self.query.is_empty() {
                ("频道列表还在加载", "稍等一下，页面报回清单就会出来")
            } else {
                ("没有匹配的频道", "换个关键字试试")
            };
            let boxr = R::new(item_x, list_top, item_w, self.px(84.0));
            self.canvas.text_center_a(
                R::new(boxr.x, boxr.y + self.px(22.0), boxr.w, self.px(24.0)),
                t1,
                small,
                WARM,
                false,
                0.66,
            );
            self.canvas.text_center_a(
                R::new(boxr.x, boxr.y + self.px(44.0), boxr.w, self.px(24.0)),
                t2,
                self.px(11.0).round() as i32,
                GOLD,
                false,
                0.45,
            );
        }

        // 滚动条
        if items.len() > visible {
            let track = R::new(
                cw - self.px(6.0),
                list_top,
                self.px(3.0),
                visible as f32 * step - gap,
            );
            self.canvas
                .fill_round_rect(track, self.px(1.5), Col::gray(255), 0.08);
            let th = (track.h * visible as f32 / items.len() as f32).max(self.px(26.0));
            let ty = track.y + (track.h - th) * (self.scroll as f32 / max_scroll.max(1) as f32);
            self.canvas.fill_round_rect(
                R::new(track.x, ty, track.w, th),
                self.px(1.5),
                GOLD,
                0.45,
            );
        }

        // 最后削一遍四个角：列表行、滚动条都会画到圆角外面去，
        // 不削的话底部两角看着还是直角（窗户四角是圆的，抽屉却是方的）
        self.canvas.clip_round(body, self.px(24.0));
    }

    /// 滚轮：向下（delta < 0）往后翻
    pub fn scroll_by(&mut self, delta: i32) -> bool {
        if !self.open || delta == 0 {
            return false;
        }
        let max_scroll = self.total.saturating_sub(self.visible);
        let old = self.scroll;
        // 一格滚轮翻三行，比一行一行挪顺手
        let step = (delta.unsigned_abs() as usize) * 3;
        self.scroll = if delta > 0 {
            self.scroll.saturating_sub(step)
        } else {
            (self.scroll + step).min(max_scroll)
        };
        self.scroll != old
    }

    /// 回车时切第一个匹配结果
    pub fn top_match(&self, cfg: &Config) -> Option<(String, String)> {
        self.items(cfg)
            .into_iter()
            .next()
            .map(|(label, target, _)| (label, target))
    }

    pub fn on_move(&mut self, x: f32, y: f32) -> bool {
        let mut idx = None;
        for (i, (r, _)) in self.rows.iter().enumerate() {
            if r.contains(x, y) {
                idx = Some(i);
                break;
            }
        }
        let changed = idx != self.hover;
        self.hover = idx;
        changed
    }

    pub fn clear_hover(&mut self) -> bool {
        let changed = self.hover.is_some();
        self.hover = None;
        changed
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<SideAct> {
        for (r, a) in &self.rows {
            if r.contains(x, y) {
                return Some(a.clone());
            }
        }
        None
    }
}

/// 只去掉空白、统一大写：用来和站点上的原始台名做逐字比较
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_uppercase())
        .collect()
}

/// 台标里显示的简称：CCTV-1 → "1"，CCTV-5+ → "5+"，湖南卫视 → "湖南"
fn badge_text(label: &str) -> String {
    if let Some(rest) = label.strip_prefix("CCTV-") {
        rest.split_whitespace()
            .next()
            .unwrap_or(rest)
            .to_string()
    } else if let Some(rest) = label.strip_prefix("CCTV") {
        // 站点的 "CCTV风云剧场频道" 这种没有横杠的写法：取紧跟 CCTV 的两个字
        let r = rest.trim_start_matches(['（', '(']);
        let s: String = r.chars().take(2).collect();
        if s.chars().count() == 2 { s } else { "CG".to_string() }
    } else {
        label.chars().take(2).collect()
    }
}

/// 台标底色：按台名散列出色相，各家台有自己的颜色，不用外部图片资源
fn badge_col(label: &str) -> Col {
    let mut hsh: u32 = 2166136261;
    for b in label.bytes() {
        hsh = (hsh ^ b as u32).wrapping_mul(16777619);
    }
    let hue = (hsh % 360) as f32;
    hsv(hue, 0.62, 0.72)
}

fn hsv(h: f32, s: f32, v: f32) -> Col {
    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |f: f32| ((f + m).clamp(0.0, 1.0) * 255.0) as u8;
    Col::new(to(r), to(g), to(b))
}

/// 搜索匹配：台名包含，或拼音首字母包含（输入 hn 能搜到湖南/河南卫视）
fn matches(label: &str, q: &str) -> bool {
    if label.to_lowercase().contains(q) {
        return true;
    }
    initials(label).contains(q)
}

fn initials(label: &str) -> String {
    let mut s = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if c.is_ascii_whitespace() || c == '-' || c == '+' {
            continue;
        } else if let Some(p) = py(c) {
            s.push(p);
        }
    }
    s
}

/// 频道名里出现的汉字的拼音首字母（覆盖站点清单与内置表的全部用字）
fn py(c: char) -> Option<char> {
    Some(match c {
        '安' | '奥' | '阿' => 'a',
        '北' | '兵' | '伯' | '班' | '巴' => 'b',
        '财' | '场' | '超' | '川' | '重' | '春' | '村' | '城' => 'c',
        '道' | '第' | '地' | '电' | '东' | '大' | '定' => 'd',
        '俄' | '儿' | '尔' => 'e',
        '法' | '方' | '风' | '福' => 'f',
        '高' | '贵' | '国' | '广' | '甘' | '桂' | '古' => 'g',
        '海' | '黑' | '河' | '湖' | '徽' | '会' | '怀' | '合' | '化' => 'h',
        '江' | '京' | '津' | '建' | '吉' | '疆' | '际' | '军' | '纪' | '剧' | '教' | '技'
        | '健' | '界' | '精' | '旧' => 'j',
        '科' | '康' | '克' | '口' => 'k',
        '龙' | '辽' | '录' | '拉' | '林' | '理' | '鲁' => 'l',
        '蒙' | '们' => 'm',
        '南' | '宁' | '农' | '女' | '内' => 'n',
        '品' | '频' | '匹' => 'p',
        '庆' | '青' | '器' | '球' | '曲' | '区' | '清' => 'q',
        '山' | '陕' | '苏' | '肃' | '视' | '赛' | '事' | '社' | '少' | '世' | '生' | '时'
        | '尚' | '深' | '四' | '色' => 's',
        '台' | '体' | '天' => 't',
        '卫' | '网' | '文' | '闻' | '湾' | '无' => 'w',
        '西' | '新' | '夏' | '性' | '戏' | '县' | '学' => 'x',
        '一' | '音' | '育' | '语' | '英' | '牙' | '业' | '云' | '影' | '艺' | '与' | '央'
        | '阳' | '乐' => 'y',
        '综' | '浙' | '圳' | '州' | '中' | '指' | '足' | '藏' | '子' | '自' => 'z',
        _ => return None,
    })
}
