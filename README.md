# TV

Windows 桌面 TV 直播壳：把 [央视频](https://www.yangshipin.cn/tv/home) 装进一个窗口，无边框、四角圆角、双击即用。

界面全部用 Rust 自己画（GDI + 分层窗口逐像素 alpha），**没有 Electron / Tauri / HTML 前端 / egui**；视频区用系统 WebView2 显示网页。

## 特性

- 免安装单文件 exe（约 1.4 MB），双击即用
- 无边框窗口 + 四角 R 角，可拖动、可拉伸、可全屏
- 底部悬浮「流金」半透明控制条，10 个按钮：频道 / 清晰度 / 上个频道 / 暂停播放 / 下个频道 / 静音 / 画中画 / 全屏 / 最小化 / 关闭
- 左侧频道抽屉：搜索（支持拼音与中文输入法）、「频道 / 收藏」页签、空闲几秒自动收起
- 全屏按 cover 等比铺满，不拉伸变形、不留黑边
- 纯净模式：去掉网页自带的广告、推荐位、控件条，只留画面
- 记住窗口位置、上次频道、收藏、清晰度

## 下载

到 [Releases](../../releases) 下载 `TV.exe` 双击运行。`config.json`（配置）和 `ystv.log`（日志）生成在 exe 同目录。

需要 Windows 10/11 + Microsoft Edge WebView2 运行时（Win11 自带；Win10 可从微软官网装 Evergreen 版）。

## 快捷键

| 键 | 作用 |
| --- | --- |
| `空格` | 暂停 / 播放 |
| `↑` `↓` | 上一个 / 下一个频道 |
| `M` | 静音 |
| `F` / 双击画面 | 全屏 |
| `C` | 打开 / 收起频道抽屉 |
| `Esc` | 退出全屏 |
| `Ctrl+Q` | 退出 |

## 自己编译

需要 Rust（edition 2024，1.85+）、Windows SDK（提供 `rc.exe`）、MSVC 工具链。

```powershell
git clone <本仓库地址> ; cd TV
cargo build --release
# 产物 target\release\yangshipin_tv.exe，改名 TV.exe 即可
```

`build.rs` 会把 `res/app.ico` 与版本信息编进 exe；找不到 `rc.exe` 只警告不报错（exe 无图标）。

## 说明

- 只是**外壳**：不抓取、不转存、不分发任何音视频，内容全部来自本机访问央视频的公开网页。
- 不绕过登录、付费、地区限制；能否播放取决于站点当时状态。
- 站点改版后可能失效，需要同步修改 `src/web.rs` 里的选择器与样式。
- 已知限制：`陕西 / 甘肃 / 吉林 / 山西 / 内蒙古 / 西藏 / 青海 / 宁夏` 8 个卫视目前在站点只有 VIP 占位，抽屉里没有。

## 许可

MIT，见 [LICENSE](LICENSE)。使用请自行确认符合央视频服务条款与内容版权。
