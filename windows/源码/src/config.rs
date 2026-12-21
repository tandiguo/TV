//! 配置与内置频道表（config.json 与 exe 同目录）。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Channel {
    /// 控制条里显示的频道名
    pub label: String,
    /// 在网页里用于查找 / 点击匹配的关键字
    pub target: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub items: Vec<Channel>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub url: String,
    pub start_fullscreen: bool,
    pub start_muted: bool,
    pub clean: bool,
    /// 鼠标静止一段时间后自动收起控制条（动一动鼠标就回来）
    pub auto_hide: bool,
    pub zoom: f32,
    /// 上次关窗时的位置尺寸（物理像素，x/y/w/h），空则用默认居中 16:9
    pub win: Option<[i32; 4]>,
    /// 上次收看的频道（启动后自动切回去）
    pub last_channel: String,
    /// 收藏的频道名（抽屉里置顶，星标点亮）
    pub fav: Vec<String>,
    /// 频道抽屉布局版本：3 = 央视卫视合并 + 补齐站点现有的 CGTN / 4K / 8K / 教育台
    pub side_ver: u32,
    /// 抽屉上次停在哪个页签：0 = 频道，1 = 收藏
    pub side_tab: u8,
    /// 用户上次选的清晰度档位（蓝光/超清/高清）；空 = 跟站点默认
    pub quality: String,
    /// 换台后是否自动把清晰度切回「上次选的档位」。
    /// 默认 **false**：站点换台给什么档位就播什么，因为自动补档会再换一次流，
    /// 画面上就是「换台好了 → 又黑一下 → 才正常播」。想要这个行为自己改成 true。
    pub restore_quality: bool,
    pub groups: Vec<Group>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            url: "https://www.yangshipin.cn/tv/home".to_string(),
            start_fullscreen: false,
            start_muted: false,
            clean: true,
            auto_hide: true,
            zoom: 1.0,
            win: None,
            last_channel: String::new(),
            fav: Vec::new(),
            side_ver: 3,
            side_tab: 0,
            quality: String::new(),
            restore_quality: false,
            groups: default_groups(),
        }
    }
}

fn ch(label: &str, target: &str) -> Channel {
    Channel {
        label: label.to_string(),
        target: target.to_string(),
    }
}

fn default_groups() -> Vec<Group> {
    // 央视和卫视合成一栏，抽屉里就是一个连续的频道列表
    vec![Group {
        name: "全部频道".into(),
        items: vec![
            ch("CCTV-1 综合", "CCTV-1"),
            ch("CCTV-2 财经", "CCTV-2"),
            ch("CCTV-3 综艺", "CCTV-3"),
            ch("CCTV-4 国际", "CCTV-4"),
            ch("CCTV-5 体育", "CCTV-5"),
            ch("CCTV-5+ 赛事", "CCTV-5+"),
            ch("CCTV-6 电影", "CCTV-6"),
            ch("CCTV-7 军事", "CCTV-7"),
            ch("CCTV-8 电视剧", "CCTV-8"),
            ch("CCTV-9 纪录", "CCTV-9"),
            ch("CCTV-10 科教", "CCTV-10"),
            ch("CCTV-11 戏曲", "CCTV-11"),
            ch("CCTV-12 社会与法", "CCTV-12"),
            ch("CCTV-13 新闻", "CCTV-13"),
            ch("CCTV-14 少儿", "CCTV-14"),
            ch("CCTV-15 音乐", "CCTV-15"),
            ch("CCTV-16 奥林匹克", "CCTV-16"),
            ch("CCTV-17 农业农村", "CCTV-17"),
            ch("CCTV-4K 超高清", "CCTV4K"),
            ch("CCTV-8K 超高清", "CCTV8K"),
            ch("CGTN 英语", "CGTN"),
            ch("CGTN 法语", "CGTN法语频道"),
            ch("CGTN 俄语", "CGTN俄语频道"),
            ch("CGTN 阿拉伯语", "CGTN阿拉伯语频道"),
            ch("CGTN 西班牙语", "CGTN西班牙语频道"),
            ch("CGTN 纪录", "CGTN外语纪录频道"),
            ch("中国教育一台", "中国教育电视台1频道"),
            ch("湖南卫视", "湖南卫视"),
            ch("浙江卫视", "浙江卫视"),
            ch("东方卫视", "东方卫视"),
            ch("江苏卫视", "江苏卫视"),
            ch("北京卫视", "北京卫视"),
            ch("安徽卫视", "安徽卫视"),
            ch("广东卫视", "广东卫视"),
            ch("深圳卫视", "深圳卫视"),
            ch("四川卫视", "四川卫视"),
            ch("湖北卫视", "湖北卫视"),
            ch("河南卫视", "河南卫视"),
            ch("山东卫视", "山东卫视"),
            ch("天津卫视", "天津卫视"),
            ch("江西卫视", "江西卫视"),
            ch("重庆卫视", "重庆卫视"),
            ch("云南卫视", "云南卫视"),
            ch("贵州卫视", "贵州卫视"),
            ch("黑龙江卫视", "黑龙江卫视"),
            ch("辽宁卫视", "辽宁卫视"),
            ch("陕西卫视", "陕西卫视"),
            ch("甘肃卫视", "甘肃卫视"),
            ch("广西卫视", "广西卫视"),
            ch("福建东南卫视", "福建东南卫视"),
            ch("吉林卫视", "吉林卫视"),
            ch("河北卫视", "河北卫视"),
            ch("山西卫视", "山西卫视"),
            ch("内蒙古卫视", "内蒙古卫视"),
            ch("新疆卫视", "新疆卫视"),
            ch("西藏卫视", "西藏卫视"),
            ch("青海卫视", "青海卫视"),
            ch("宁夏卫视", "宁夏卫视"),
            ch("海南卫视", "海南卫视"),
        ],
    }]
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Config {
    pub fn path() -> PathBuf {
        exe_dir().join("config.json")
    }

    pub fn load() -> Self {
        let p = Self::path();
        match std::fs::read_to_string(&p) {
            Ok(s) => match serde_json::from_str::<Config>(&s) {
                Ok(mut c) => {
                    if c.groups.is_empty() {
                        c.groups = default_groups();
                    }
                    if c.zoom <= 0.0 {
                        c.zoom = 1.0;
                    }
                    if c.side_ver < 2 {
                        c.merge_groups();
                        c.save();
                    }
                    if c.side_ver < 3 {
                        c.refresh_channels();
                        c.save();
                    }
                    c
                }
                Err(e) => {
                    crate::logln(&format!("config.json 解析失败({e})，使用默认配置"));
                    Config::default()
                }
            },
            Err(_) => {
                let c = Config::default();
                c.save();
                c
            }
        }
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), s);
        }
    }

    pub fn flat_channels(&self) -> Vec<Channel> {
        let mut v = Vec::new();
        for g in &self.groups {
            v.extend(g.items.iter().cloned());
        }
        v
    }

    /// 旧版 config 迁移：把「央视」「卫视」合到一栏、丢掉「地方」，
    /// 让升级后的抽屉是一个连续列表（用户手改过的分组内容都保留下来）。
    pub fn merge_groups(&mut self) {
        let mut items: Vec<Channel> = Vec::new();
        for g in &self.groups {
            if g.name == "地方" {
                continue;
            }
            for c in &g.items {
                if !items.iter().any(|x| x.label == c.label) {
                    items.push(c.clone());
                }
            }
        }
        if items.is_empty() {
            items = default_groups()[0].items.clone();
        }
        self.groups = vec![Group {
            name: "全部频道".into(),
            items,
        }];
        self.side_ver = 2;
    }

    /// v3 迁移：内置表补了站点现有的 CGTN 五套外语、CCTV-4K/8K、CCTV-17 之后的教育台，
    /// 并把「东南卫视」改成站点实际的「福建东南卫视」。按内置表重建列表，
    /// 但用户自己加的台（内置表里没有的台名）原样追加在末尾，收藏与顺序尽量保留。
    pub fn refresh_channels(&mut self) {
        let builtin = default_groups()[0].items.clone();
        let mut extras: Vec<Channel> = Vec::new();
        for g in &self.groups {
            for c in &g.items {
                // 「东南卫视」是被改名成「福建东南卫视」的旧条目，不算用户自己加的台
                if c.label == "东南卫视" {
                    continue;
                }
                if !builtin.iter().any(|b| b.label == c.label)
                    && !extras.iter().any(|x| x.label == c.label)
                {
                    extras.push(c.clone());
                }
            }
        }
        let mut items = builtin;
        items.extend(extras);
        self.groups = vec![Group {
            name: "全部频道".into(),
            items,
        }];
        // 收藏里可能还留着改名前的旧台名
        for f in self.fav.iter_mut() {
            if f == "东南卫视" {
                *f = "福建东南卫视".to_string();
            }
        }
        let labels: Vec<String> = self.groups[0].items.iter().map(|c| c.label.clone()).collect();
        self.fav.retain(|f| labels.iter().any(|l| l == f));
        self.side_ver = 3;
    }

    /// 点星标：已收藏就取消，返回新状态
    pub fn toggle_fav(&mut self, label: &str) -> bool {
        if let Some(i) = self.fav.iter().position(|f| f == label) {
            self.fav.remove(i);
            false
        } else {
            self.fav.push(label.to_string());
            true
        }
    }

    pub fn is_fav(&self, label: &str) -> bool {
        self.fav.iter().any(|f| f == label)
    }

    /// 用站点的实际频道清单重建「全部频道」：顺序完全跟站点一致，
    /// `(VIP)` 付费台整条剔除，其余（含 `(限免)` 和站点的 4K/8K/多线路台）全部保留。
    /// 台名优先用内置表里的中文名，对不上就直接用站点自己的台名。
    /// 返回是否真的变动（变了才需要重绘抽屉 / 落盘）。
    pub fn sync_site_channels(&mut self, site: &[String]) -> bool {
        if site.is_empty() {
            return false;
        }
        // 内置表当字典用：归一化 target -> 中文名
        let dict: Vec<(String, String)> = default_groups()[0]
            .items
            .iter()
            .map(|c| (norm_name(&c.target), c.label.clone()))
            .collect();
        let mut items: Vec<Channel> = Vec::new();
        let mut free_n = 0;
        for raw in site {
            let t = raw.trim();
            if t.is_empty() || t.to_uppercase().contains("VIP") {
                continue;
            }
            let k = norm_name(t);
            let (label, target) = if k.contains("限免") {
                // 站点上这几个台没有台名，只有 "(限免)" 占位，
                // 用序号区分；target 带 #n，切台时取清单里第 n 个同名项
                free_n += 1;
                (format!("限免频道 {free_n}"), format!("(限免)#{free_n}"))
            } else if let Some(l) = overrides(&k) {
                (l.to_string(), t.to_string())
            } else if let Some(l) = dict_label(&dict, &k) {
                (l, t.to_string())
            } else {
                (t.replace('）', ")"), t.to_string())
            };
            if items.iter().any(|c| c.label == label) {
                continue;
            }
            items.push(Channel { label, target });
        }
        if items.is_empty() {
            return false;
        }
        let same = {
            let cur = &self.groups[0].items;
            cur.len() == items.len()
                && cur
                    .iter()
                    .zip(items.iter())
                    .all(|(a, b)| a.label == b.label && a.target == b.target)
        };
        if same {
            return false;
        }
        self.groups = vec![Group {
            name: "全部频道".into(),
            items,
        }];
        // 台名可能变了（比如站点把 CCTV-16 拆成 HD / 4K 两条），收藏里失效的清掉
        let labels: Vec<String> = self.groups[0].items.iter().map(|c| c.label.clone()).collect();
        self.fav.retain(|f| labels.iter().any(|l| l == f));
        true
    }
}

/// 归一化站点台名：去掉空白和分隔符、转大写（与 main.rs 的 norm_ch 同规则）
fn norm_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .filter(|c| !matches!(c, '-' | '_' | '·' | ':' | '：' | '|' | '｜'))
        .flat_map(|c| c.to_uppercase())
        .collect()
}

/// 站点上出现、但内置表里没有的台：名字直接定死，别让前缀匹配串到相近的台
fn overrides(k: &str) -> Option<&'static str> {
    if k.starts_with("CCTV16(4K") {
        return Some("CCTV-16 4K");
    }
    if k.starts_with("CCTV16HD") {
        return Some("CCTV-16 高清");
    }
    if k.starts_with("CCTV16") {
        return Some("CCTV-16 奥林匹克");
    }
    None
}

/// 字典匹配：等值 → 站点名以字典项为前缀 → 字典项以站点名为前缀，取最长的那个
fn dict_label(dict: &[(String, String)], k: &str) -> Option<String> {
    if let Some((_, l)) = dict.iter().find(|(t, _)| t == k) {
        return Some(l.clone());
    }
    let mut best: Option<(usize, String)> = None;
    for (t, l) in dict {
        let hit = if k.starts_with(t.as_str()) {
            Some(t.chars().count())
        } else if t.starts_with(k) {
            Some(k.chars().count())
        } else {
            None
        };
        if let Some(n) = hit {
            if best.as_ref().map_or(true, |(bn, _)| n > *bn) {
                best = Some((n, l.clone()));
            }
        }
    }
    best.map(|(_, l)| l)
}
