# TV

央视频（yangshipin.cn）网页的**自绘播放外壳**：把网页当成播放引擎，界面（控制条、频道抽屉、加载环、提示气泡）全部用原生绘制重写，不注入、不改动站点逻辑。

包含两个客户端：

| | Windows 桌面版 | 安卓 / 安卓 TV 版 |
| --- | --- | --- |
| 语言 | Rust（`tao` + `wry`/WebView2） | Java（Activity + 系统 WebView） |
| 界面 | 全部 Rust 逐像素自绘（无 HTML 前端） | 全部 Canvas 自绘覆盖层 |
| 前端框架 | 不用 Electron / Tauri / egui | 不用任何 UI 框架 |
| 产物 | `TV.exe` 单文件免安装 | `TV-android.apk` |
| 平台 | Windows 10 / 11 x64 | Android 7.0+（含 Android TV 遥控器） |

两端界面与交互保持一致：底部“流金”控制条、左侧频道抽屉（按省份分组 + 中文搜索）、启动/换台/切换清晰度的金色圆环、正在/已经 双态提示气泡。

## 界面预览

桌面版

![桌面版界面](docs/桌面版-界面.png)
![启动遮罩](docs/桌面版-启动遮罩.png)
![正在换台](docs/桌面版-正在换台.png)
![已经换台](docs/桌面版-已经换台.png)
![正在切换清晰度](docs/桌面版-正在切换清晰度.png)

安卓版

![安卓版播放中](docs/安卓版-播放中.png)
![安卓版频道抽屉](docs/安卓版-频道抽屉.png)
![手机控制条](docs/安卓版-手机控制条.png)

## 功能

**通用**

- 直播频道列表，按省份/类型分组，支持中文搜索定位
- 收藏频道（可置顶）
- 换台严格按列表顺序（上一个 / 下一个）
- 画质切换（蓝光 1080P / 超清 720P / 高清 540P），同一路频道的不同清晰度独立列出，不合并
- 记住上次播放的频道、收藏、音量、清晰度与窗口位置
- 加载 / 换台 / 切换清晰度时的金色圆环动效（弧线真实旋转，不用静态整圆）
- 气泡提示分“正在…… / 已经……”两阶段，动作完成后延迟数秒再消失

**桌面版**

- 无边框窗口，四角圆角，窗口按视频比例自适应
- 底部悬浮圆角半透明控制条：频道 / 清晰度 / 上个频道 / 暂停 / 下个频道 / 静音 / 画中画 / 全屏 / 最小化 / 关闭
- 左侧竖抽屉频道列表，鼠标拖放导入 m3u / txt / json 直播源
- 全屏采用 cover 内裁（铺满不变形，不留黑边）
- 启动自动播放上次频道

**安卓版**

- 横屏全屏播放，控制条 8 键布局
- 上下滑动调亮度 / 音量，轻点唤醒控制条
- 支持遥控器方向键与确认键（Android TV）

## 目录结构

```
TV/
├─ src/                    桌面版 Rust 源码
│  ├─ main.rs              主循环、命令分发、换台/清晰度状态机
│  ├─ win.rs               窗口创建（无边框、圆角、DPI）
│  ├─ web.rs               WebView2 初始化 + 注入 JS + 站点状态回传
│  ├─ bridge.rs            与页面 JS 的共享状态
│  ├─ bar.rs               底部控制条绘制与命中测试
│  ├─ sidebar.rs           左侧频道抽屉
│  ├─ cover.rs             启动/换台/清晰度遮罩（金色旋转圆弧）
│  ├─ osd.rs               提示气泡
│  ├─ icons.rs             矢量图标
│  ├─ canvas.rs            极简 2D 绘制层（GDI）
│  └─ config.rs            配置读写
├─ res/                    图标等资源
├─ Cargo.toml / build.rs   构建配置
├─ android/                安卓版
│  ├─ src/com/tv/app/*.java
│  ├─ assets/web/init.js   注入到站点的 JS（频道解析、画质切换、事件上报）
│  ├─ res/                 资源（图标需先运行 make_icons.ps1 生成）
│  ├─ AndroidManifest.xml
│  ├─ build.ps1            纯命令行打包（aapt2 + d8 + apksigner）
│  ├─ make_icons.ps1       由 res/app.png 生成各密度启动图标
│  └─ make_banner.ps1      生成 TV 版横版 banner
└─ docs/                   截图
```

## 构建

### 桌面版（Windows）

需要 Rust stable（MSVC 工具链）和 WebView2 Runtime（Win10/11 一般已自带）。

```powershell
cargo build --release
# 产物：target\release\yangshipin_tv.exe（重命名为 TV.exe 即可用）
```

运行后同目录会生成 `config.json`（频道收藏、窗口位置、画质记忆等）和 `ystv.log`（运行日志，排查问题用）。

### 安卓 / 安卓 TV 版

需要 JDK 17 + Android SDK（`aapt2`、`d8`、`apksigner`、`android.jar`）。

```powershell
# 1) 先生成图标和 banner
.\make_icons.ps1
.\make_banner.ps1
# 2) 打包（脚本顶部按自己的 SDK 路径改 JDK / ANDROID_HOME）
.\build.ps1
# 产物：build\TV-android.apk
```

> 仓库内的 APK / EXE 成品请到 [Releases](../../releases) 下载，源码仓库不放大二进制文件。

## 配置说明（桌面版 `config.json`）

| 字段 | 含义 |
| --- | --- |
| `last_channel` | 上次播放的频道名 |
| `fav` | 收藏频道列表 |
| `quality` | 记住的清晰度档位 |
| `restore_quality` | 换台后是否自动切回记住的清晰度（默认 `false`，即沿用站点当前档位，避免二次起播黑屏） |
| `vol` / `muted` | 音量与静音状态 |
| `win` | 窗口位置与大小 |
| `side_tab` | 频道抽屉当前页签 |

## 实现要点

- **不做二次解码**：视频播放完全交给站点页面，外壳只负责界面与指令，因此清晰度、线路、限免等逻辑天然与官网一致。
- **换台后不自动改画质**：出图瞬间若回补上次档位，站点会重新拉流（`emptied → loadstart → waiting`），表现为“换台好后又黑一下”。改为沿用站点当前档位后该现象消失。
- **撤遮罩的时机**：要等 `video.readyState >= 3` 且处于 `playing` 才撤，否则会先露出空帧。
- **圆弧是弧度不是角度**：绘制接口 `arc(cx, cy, r, a0, a1, ...)` 收弧度，早期传角度会导致弧线绕成乱线、看起来像不动的整圆。

## 免责声明

本项目仅供个人学习研究使用，与央视频 / 央视网无任何关联，未获其授权。

- 请勿用于商业用途，请勿二次分发、转售或用于任何盈利场景。
- 所有视频内容版权归原平台及权利人所有，本项目不存储、不分发任何视频流。
- 站点页面结构或接口变更可能导致功能失效，本项目不保证长期可用。
- 使用本项目产生的任何后果由使用者自行承担。

## 许可

见 [LICENSE](LICENSE)。
