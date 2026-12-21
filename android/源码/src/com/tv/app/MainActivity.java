package com.tv.app;

import android.app.Activity;
import android.app.PictureInPictureParams;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Rational;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.webkit.ConsoleMessage;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.util.ArrayList;

/** TV：WebView 放网页画面，界面（控制条/抽屉/提示）全部自绘 */
public class MainActivity extends Activity implements BarView.Listener, DrawerView.Listener {

    private static final String HOME = "https://www.yangshipin.cn/tv/home";
    private static final String UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
            + "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

    private WebView web;
    static long T0 = android.os.SystemClock.uptimeMillis();
    private boolean fastStarted = false;
    private BarView bar;
    private DrawerView drawer;
    private OsdView osd;
    private LoadingView loading;
    private Cfg cfg;
    private String initJs = "";

    private final Handler ui = new Handler(Looper.getMainLooper());

    private boolean paused = false, muted = false, sideOpen = false;
    /** 暂停 / 静音 的提示挂着不走（恢复后清掉） */
    private boolean pauseSticky = false, muteSticky = false;
    /** 气泡当前是否挂在「动作进行中」状态 */
    private boolean osdSticky = false;
    /** 画面填充：true=铺满屏幕（等比裁剪），false=正常显示（完整画面） */
    private boolean cover = false;
    private String chName = "", quality = "";
    private int curIdx = -1;
    /** 开机续播：上次退出的那个台 */
    private String resumeLabel = "";
    private boolean resumeDone = false;
    /** 播放中途卡住（缓存中）状态：此时遮罩文案由 stall 掌控，别被普通加载覆盖 */
    private boolean stalling = false;
    /** 屏幕亮度 0~100（手势调，存在配置里） */
    private int bright = 100;

    private final Runnable hideBarTask = new Runnable() {
        @Override
        public void run() {
            hideBar();
        }
    };
    private final Runnable hideDrawerTask = new Runnable() {
        @Override
        public void run() {
            if (drawer.getVisibility() == View.VISIBLE && !drawer.isSearchFocused()) closeDrawer();
        }
    };

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Ui.init(this);
        cfg = Cfg.get(this);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        applyImmersive();
        // 亮度：沿用上次手势调好的值
        bright = cfg.bright;
        applyBrightness(bright);

        initJs = readAsset("web/init.js");

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);

        web = new TvWebView(this);
        web.setBackgroundColor(Color.BLACK);
        web.setFocusable(false);
        web.setFocusableInTouchMode(false);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setUserAgentString(UA);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setSupportZoom(false);
        s.setBuiltInZoomControls(false);
        s.setDisplayZoomControls(false);
        s.setJavaScriptCanOpenWindowsAutomatically(true);
        s.setAllowFileAccess(false);
        s.setCacheMode(WebSettings.LOAD_DEFAULT);
        // 我们只显示视频，页面上的图片一律不下载：省流量、少请求，启动和换台都更快
        s.setLoadsImagesAutomatically(false);
        s.setBlockNetworkImage(true);
        s.setDatabaseEnabled(true);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            s.setMixedContentMode(WebSettings.MIXED_CONTENT_ALWAYS_ALLOW);
        }
        web.addJavascriptInterface(new Bridge(), "TvHost");
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(ConsoleMessage m) {
                return true;
            }
        });
        web.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageStarted(WebView v, String url, android.graphics.Bitmap fav) {
                fastStarted = false;
                stalling = false;
                android.util.Log.i("TV", "pageStarted +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
                v.evaluateJavascript(initJs, null);
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                android.util.Log.i("TV", "pageFinished +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
                v.evaluateJavascript(initJs, null);
                // 页面重载后把当前填充模式重新应用一次
                v.evaluateJavascript("window.__tvSetFit&&__tvSetFit('" + (cover ? "cover" : "contain") + "')", null);
                // 手势亮度：把当前亮度同步给页面并立刻套上，滑动起点才不会跳
                v.evaluateJavascript("window.__tvSetBright?__tvSetBright(" + bright + "):(window.__tvBrightPct=" + bright + ")", null);
                refreshList();
                if (!resumeDone && resumeLabel != null && !resumeLabel.isEmpty()) {
                    resumeDone = true;
                    eval("window.__tvResume&&__tvResume(" + JSONObject.quote(resumeLabel) + ")");
                    android.util.Log.i("TV", "jsdbg resume-arm " + resumeLabel
                            + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
                }
                // 清晰度一律跟站点默认（1080P 蓝光），启动时不再自动降档
                fastStarted = true;
            }

            @Override
            public void onReceivedError(WebView v, WebResourceRequest req, WebResourceError err) {
                if (req != null && req.isForMainFrame()) {
                    osd.show("网页加载失败：" + err.getDescription());
                }
            }

            @Override
            public android.webkit.WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest req) {
                String u = req.getUrl() == null ? "" : req.getUrl().toString();
                String lu = u.toLowerCase();
                // 图片（缩略图/封面/背景图）我们根本不用显示，直接掐掉，省下大量请求时间
                if (isImageUrl(lu) || isAdUrl(lu)) {
                    return new android.webkit.WebResourceResponse("text/plain", "utf-8",
                            new java.io.ByteArrayInputStream(new byte[0]));
                }
                return null;
            }
        });
        root.addView(web, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));


        loading = new LoadingView(this);
        loading.setVisibility(View.GONE);
        root.addView(loading, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));

        osd = new OsdView(this);
        root.addView(osd, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));

        bar = new BarView(this);
        bar.setListener(this);
        // 整屏铺一层，自己只吃控制条范围内的触摸，条外的点击照常落到画面/网页
        FrameLayout.LayoutParams blp = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT);
        bar.setVisibility(View.GONE);
        root.addView(bar, blp);
        osd.setBottomOffset(bar.barHeightPx());

        drawer = new DrawerView(this);
        drawer.setListener(this);
        FrameLayout.LayoutParams dlp = new FrameLayout.LayoutParams(drawer.drawerWidthPx(),
                ViewGroup.LayoutParams.MATCH_PARENT);
        dlp.gravity = android.view.Gravity.TOP | android.view.Gravity.LEFT;
        dlp.topMargin = Ui.dpi(10f);
        dlp.bottomMargin = bar.barHeightPx() + Ui.dpi(6f);
        drawer.setVisibility(View.GONE);
        root.addView(drawer, dlp);

        setContentView(root);
        applyLayoutSizes();

        setLoading(true);
        refreshList();
        // 开机续播：记住上次退出的台，页面起来后自动点回去
        resumeLabel = cfg.last == null ? "" : cfg.last.trim();
        if (!resumeLabel.isEmpty()) {
            chName = resumeLabel;
            curIdx = cfg.indexOfSite(resumeLabel);
            refreshList();
        }
        web.loadUrl(HOME);

        ui.postDelayed(new Runnable() {
            @Override
            public void run() {
                showBar(false);
            }
        }, 1200);
    }

    /** 快速起播：偏好蓝光/超清时，先用高清拉流出画面，播稳 6 秒后再切回偏好清晰度 */
    private void maybeFastStart() {
        if (fastStarted) return;
        fastStarted = true;
        String pref = (cfg.quality == null || cfg.quality.isEmpty()) ? "蓝光" : cfg.quality.trim();
        final String head = pref.split("\\s+")[0];
        android.util.Log.i("TV", "jsdbg fastStart pref=" + pref + " head=" + head);
        if (!(head.startsWith("蓝光") || head.startsWith("超清") || head.startsWith("4K"))) return;
        eval("window.__tv&&__tvFastStart&&__tvFastStart('高清','" + head + "',6000)");
    }

    /** 加载中遮罩：黑底 + 转圈，替换网站自带的播放键占位图 */
    private void setLoading(boolean on) {
        setLoading(on, "加载中");
    }

    private void setLoading(boolean on, String text) {
        if (loading == null) return;
        ui.removeCallbacks(loadingTimeout);
        if (on) {
            // 换台 / 重连时把暂停、静音的挂条状态清掉，免得新台起来后弹一句无关的「播放中」
            pauseSticky = false;
            muteSticky = false;
            ui.postDelayed(loadingTimeout, 30000);
        }
        loading.setLoading(on, text);
        // 画面出来了（动作完成）气泡再多留几秒才消失
        if (!on) osdDone();
    }

    /** 动作进行中：气泡挂住不消失 */
    private void osdHold(String text) {
        osdSticky = true;
        osd.showHold(text);
    }

    /** 短暂提示（播放中 / 已取消静音）过去后，如果还停在暂停状态，把「暂停中」挂回去 */
    private void reshowPauseLater() {
        if (!paused) return;
        ui.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (paused && osd != null && !osd.isShowing()) {
                    pauseSticky = true;
                    osd.showHold("暂停中");
                }
            }
        }, OsdView.HOLD_MS + 300);
    }

    /** 动作完成：气泡从现在起再留 3 秒 */
    private void osdDone() {
        if (!osdSticky) return;
        osdSticky = false;
        osd.release(3000);
    }

    private final Runnable loadingTimeout = new Runnable() {
        @Override
        public void run() {
            if (loading != null && loading.isLoading()) loading.setLoading(false);
        }
    };

    /** 按当前屏幕尺寸重算控制条/提示/抽屉的尺寸（换设备、旋转、分屏都会走这里） */
    private void applyLayoutSizes() {
        if (bar != null) bar.requestLayout();
        if (osd != null) osd.setBottomOffset(bar != null ? bar.barHeightPx() : 0);
        if (drawer != null) {
            ViewGroup.LayoutParams p = drawer.getLayoutParams();
            if (p instanceof FrameLayout.LayoutParams) {
                FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) p;
                lp.width = drawer.drawerWidthPx();
                lp.topMargin = Ui.dpi(10f);
                lp.bottomMargin = (bar != null ? bar.barHeightPx() : 0) + Ui.dpi(6f);
                drawer.setLayoutParams(lp);
            }
        }
    }

    @Override
    public void onConfigurationChanged(android.content.res.Configuration cfg) {
        super.onConfigurationChanged(cfg);
        Ui.init(this);
        applyLayoutSizes();
    }

    /* ----------------------------- 自动收起 ----------------------------- */

    private void showBar(boolean focus) {
        bar.setVisibility(View.VISIBLE);
        bar.setAlpha(1f);
        bar.setFocusMode(focus);
        ui.removeCallbacks(hideBarTask);
        ui.postDelayed(hideBarTask, 2800);
    }

    private void hideBar() {
        ui.removeCallbacks(hideBarTask);
        bar.setVisibility(View.GONE);
        bar.clearFocusRing();
    }

    private boolean barShown() {
        return bar.getVisibility() == View.VISIBLE;
    }

    private void openDrawer() {
        sideOpen = true;
        hideBar();
        drawer.setVisibility(View.VISIBLE);
        refreshList();
        drawer.scrollToCurrent();
        drawer.focusList();
        resetDrawerTimer();
        bar.setState(paused, muted, quality, true);
    }

    private void closeDrawer() {
        sideOpen = false;
        ui.removeCallbacks(hideDrawerTask);
        drawer.clearSearchFocus();
        drawer.setVisibility(View.GONE);
        bar.setState(paused, muted, quality, false);
    }

    private void resetDrawerTimer() {
        ui.removeCallbacks(hideDrawerTask);
        ui.postDelayed(hideDrawerTask, 9000);
    }

    /* ----------------------------- 数据同步 ----------------------------- */

    private void refreshList() {
        ArrayList<String> chs = new ArrayList<>(cfg.channels);
        ArrayList<String> fav = new ArrayList<>(cfg.favs);
        drawer.setData(chs, fav, chName, drawer.getTab());
        bar.setState(paused, muted, quality, sideOpen);
    }

    private void eval(String js) {
        try {
            web.evaluateJavascript(js, null);
        } catch (Throwable ignored) {
        }
    }

    /** 图片类请求（缩略图、封面、背景图）：我们只用自绘界面，全部拦掉 */
    private static boolean isImageUrl(String u) {
        if (u.isEmpty()) return false;
        int q = u.indexOf('?');
        String p = q >= 0 ? u.substring(0, q) : u;
        if (p.endsWith(".jpg") || p.endsWith(".jpeg") || p.endsWith(".png") || p.endsWith(".webp")
                || p.endsWith(".gif") || p.endsWith(".svg") || p.endsWith(".ico") || p.endsWith(".bmp")) {
            return true;
        }
        return u.contains("imageview2") || u.contains("imageprocess") || u.contains("imageslim")
                || u.contains("imagemogr2");
    }

    /** 广告与统计请求：直接拦掉，别在启动关键路径上抢带宽 */
    private static boolean isAdUrl(String u) {
        if (u.isEmpty()) return false;
        String[] bad = {"hm.baidu.com", "cnzz.com", "doubleclick", "googlesyndication",
                "google-analytics", "pos.baidu.com", "tanx.com", "adsmind", "gdt.qq.com",
                "umeng.com", "miaozhen", "admaster", "cpro.baidu", "eclick", "pagead"};
        for (String b : bad) {
            if (u.contains(b)) return true;
        }
        return false;
    }

    private String readAsset(String path) {        StringBuilder sb = new StringBuilder();
        try {
            InputStream in = getAssets().open(path);
            BufferedReader br = new BufferedReader(new InputStreamReader(in, "UTF-8"));
            String line;
            while ((line = br.readLine()) != null) sb.append(line).append('\n');
            br.close();
        } catch (Exception ignored) {
        }
        return sb.toString();
    }

    /** 网页上报的消息都从这里进来（已切到主线程） */
    private void onWebMessage(JSONObject o) {
        String t = o.optString("t");
        if ("state".equals(t)) {
            paused = o.optBoolean("paused", false);
            muted = o.optBoolean("muted", false);
            String ch = o.optString("ch", "");
            quality = o.optString("q", quality);
            if (!ch.isEmpty() && !ch.equals(chName)) {
                chName = ch;
                int idx = cfg.indexOfSite(ch);
                if (idx >= 0) {
                    curIdx = idx;
                    cfg.setLast(this, cfg.channels.get(idx));
                }
                drawer.setData(new ArrayList<>(cfg.channels), new ArrayList<>(cfg.favs), chName, sideOpen ? 1 : 0);
            }
            if (!quality.isEmpty()) cfg.setQuality(this, quality);
            bar.setState(paused, muted, quality, sideOpen);
            // 暂停 / 静音的提示：按钮按下时立刻报，这里只做纠偏与保活
            if (!paused) pauseSticky = false;
            if (!muted) muteSticky = false;
            if (paused && pauseSticky && !osd.isShowing()) osd.showHold("暂停中");
            if (muted && muteSticky && !osd.isShowing()) osd.showHold("静音中");
        } else if ("chs".equals(t)) {
            JSONArray arr = o.optJSONArray("list");
            if (arr == null) return;
            ArrayList<String> list = new ArrayList<>();
            for (int i = 0; i < arr.length(); i++) {
                String v = arr.optString(i, "");
                if (!v.isEmpty()) list.add(v);
            }
            if (cfg.setChannels(this, list)) {
                if (curIdx < 0 && !cfg.last.isEmpty()) curIdx = cfg.indexOfSite(cfg.last);
                refreshList();
            }
        } else if ("click".equals(t)) {
            if (sideOpen) closeDrawer();
            else showBar(false);
        } else if ("dbl".equals(t)) {
            toggleFit();
        } else if ("nav".equals(t)) {
            switchChannel(o.optInt("dir", 1));
        } else if ("vol".equals(t)) {
            changeVolume(o.optInt("dir", 1) * 2);
        } else if ("dbg".equals(t)) {
            android.util.Log.i("TV", "jsdbg " + o.optString("s", "") + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
        } else if ("qb".equals(t)) {
            // 开始切换清晰度：气泡先报目标名称，按钮保持原样，等真正切完再改
            String q = o.optString("q", "");
            android.util.Log.i("TV", "jsdbg qb " + q + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
            if (!q.isEmpty()) osdHold("正在切换到 " + q);
        } else if ("qe".equals(t)) {
            String full = o.optString("q", "");
            String head = o.optString("head", "");
            android.util.Log.i("TV", "jsdbg qe full=" + full + " head=" + head + " ok=" + o.optBoolean("ok", false)
                    + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
            if (o.optBoolean("ok", false) && !full.isEmpty()) {
                quality = head.isEmpty() ? full : head;
                cfg.setQuality(this, quality);
                bar.setState(paused, muted, quality, sideOpen);
                osdSticky = false;
                osd.show("已切换到 " + full);
            } else {
                osdSticky = false;
                osd.show("清晰度没切成功，可以再试一次");
            }
        } else if ("q".equals(t)) {
            // 快速起播结束：切回偏好清晰度（同样等真的切完再更新按钮）
            String full = o.optString("q", "");
            String head = o.optString("head", "");
            osdSticky = false;
            if (o.optBoolean("ok", false) && !head.isEmpty()) {
                quality = head;
                cfg.setQuality(this, head);
                bar.setState(paused, muted, head, sideOpen);
                osd.show("已切回 " + (full.isEmpty() ? head : full));
            }
        } else if ("resumed".equals(t)) {
            String ch = o.optString("ch", "");
            android.util.Log.i("TV", "jsdbg resumed " + ch
                    + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
            if (!ch.isEmpty()) {
                chName = ch;
                int idx = cfg.indexOfSite(ch);
                if (idx >= 0) {
                    curIdx = idx;
                    cfg.setLast(this, cfg.channels.get(idx));
                }
                setLoading(true);
                osdHold("继续播放 " + ch);
                drawer.setData(new ArrayList<>(cfg.channels), new ArrayList<>(cfg.favs), chName, sideOpen ? 1 : 0);
            }
        } else if ("stall".equals(t)) {
            // 播放中途卡住：转圈提示「缓存中…」，恢复后自动收掉
            boolean on = o.optBoolean("on", false);
            android.util.Log.i("TV", "jsdbg stall " + (on ? "on" : "off") + " ct=" + o.optInt("ct", -1)
                    + " n=" + o.optInt("n", 0) + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
            if (on) {
                stalling = true;
                setLoading(true, "缓存中…");
            } else {
                stalling = false;
                setLoading(false);
            }
        } else if ("suggestLow".equals(t)) {
            // 连续卡了好几次：提示降低清晰度（不自动改，避免擅自动用户的画面）
            android.util.Log.i("TV", "jsdbg suggestLow n=" + o.optInt("n", 0) + " h=" + o.optInt("h", 0));
            osd.show("网络不太稳，按「清晰度」键降一档更流畅");
        } else if ("hardReload".equals(t)) {
            // 彻底救不回来：重载页面，并把当前台接回去
            String ch = o.optString("ch", "");
            android.util.Log.i("TV", "jsdbg hardReload ch=" + ch
                    + " +" + (android.os.SystemClock.uptimeMillis() - T0) + "ms");
            if (!ch.isEmpty()) resumeLabel = ch;
            resumeDone = false;
            stalling = false;
            setLoading(true, "重新连接…");
            if (web != null) web.reload();
        } else if ("vol".equals(t)) {
            // 右半边上下滑：音量（JS 已经把 video.volume 改好了，这里只负责提示条）
            osd.showLevel(0, o.optInt("v", 100));
        } else if ("bright".equals(t)) {
            // 左半边上下滑：亮度
            setBrightness(o.optInt("v", 100));
        } else if ("loading".equals(t)) {
            // 卡住转圈期间以「缓存中…」为准，不被普通加载状态改写
            if (!stalling) setLoading(o.optBoolean("on", false));
        }
    }

    /** 网页桥：只在主线程里处理，避免在 WebView 的 JS 线程里动 UI */
    private class Bridge {
        @JavascriptInterface
        public void post(String json) {
            try {
                final JSONObject o = new JSONObject(json);
                ui.post(new Runnable() {
                    @Override
                    public void run() {
                        onWebMessage(o);
                    }
                });
            } catch (Exception ignored) {
            }
        }
    }

    /* ----------------------------- 动作 ----------------------------- */

    private void switchChannel(int dir) {
        int n = cfg.channels.size();
        if (n == 0) {
            osd.show("频道清单还没加载好，稍等一下");
            return;
        }
        int base = curIdx >= 0 ? curIdx : (chName.isEmpty() ? -1 : cfg.indexOfSite(chName));
        int idx;
        if (base < 0) idx = dir >= 0 ? 0 : n - 1;
        else idx = ((base + dir) % n + n) % n;
        clickChannel(idx);
    }

    private void clickChannel(int idx) {
        if (idx < 0 || idx >= cfg.channels.size()) return;
        curIdx = idx;
        String label = cfg.channels.get(idx);
        setLoading(true);
        osdHold(label);
        cfg.setLast(this, label);
        eval("window.__tv&&__tv.clickChannel(" + idx + ")");
        // 换台后清晰度也交给站点默认（1080P 蓝光），不再自动补切
        fastStarted = true;
        if (sideOpen) drawer.setData(new ArrayList<>(cfg.channels), new ArrayList<>(cfg.favs), label, 1);
    }

    private void changeVolume(int steps) {
        web.evaluateJavascript("window.__tv?__tv.volume(" + steps + "):-1", new android.webkit.ValueCallback<String>() {
            @Override
            public void onReceiveValue(String value) {
                try {
                    int pct = Integer.parseInt(value.replace("\"", ""));
                    if (pct >= 0) osd.showLevel(0, pct);
                } catch (Exception ignored) {
                }
            }
        });
    }

    /** 亮度在网页里对 video 做 filter:brightness()，不加覆盖层：不挡触摸、不破坏视频合成 */
    private void applyBrightness(int pct) {
        bright = Math.max(0, Math.min(100, pct));
        eval("window.__tvSetBright&&__tvSetBright(" + bright + ")");
    }

    private void setBrightness(int pct) {
        applyBrightness(pct);
        osd.showLevel(1, bright);
        // 滑动时会连着来几十条，等手停下来再落盘，别每帧写一次配置
        ui.removeCallbacks(saveBrightTask);
        ui.postDelayed(saveBrightTask, 700);
    }

    private final Runnable saveBrightTask = new Runnable() {
        @Override
        public void run() {
            cfg.setBright(MainActivity.this, bright);
        }
    };

    /** 铺满屏幕 ⇄ 正常显示（完整画面，可能留黑边）；界面始终沉浸式全屏 */
    private void toggleFit() {
        cover = !cover;
        eval("window.__tvSetFit&&__tvSetFit('" + (cover ? "cover" : "contain") + "')");
        bar.setFit(cover);
        osd.show(cover ? "铺满屏幕" : "正常显示");
    }

    private void applyImmersive() {
        View decor = getWindow().getDecorView();
        decor.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    private void enterPip() {
        if (tryEnterPip()) return;
        osd.show("这台设备不支持画中画");
    }

    /** silent=true 时不弹提示（按 Home 键自动进画中画的那条路径） */
    private boolean tryEnterPip() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                && getPackageManager().hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            try {
                PictureInPictureParams.Builder p = new PictureInPictureParams.Builder();
                p.setAspectRatio(new Rational(16, 9));
                enterPictureInPictureMode(p.build());
                return true;
            } catch (Throwable ignored) {
            }
        }
        return false;
    }

    @Override
    public void onPictureInPictureModeChanged(boolean inPip, Configuration conf) {
        super.onPictureInPictureModeChanged(inPip, conf);
        if (inPip) {
            hideBar();
            closeDrawer();
            bar.setVisibility(View.GONE);
            drawer.setVisibility(View.GONE);
            osd.setVisibility(View.GONE);
        } else {
            osd.setVisibility(View.VISIBLE);
            showBar(false);
        }
    }

    /* ----------------------------- 控制条回调 ----------------------------- */

    @Override
    public void onBarAction(int i) {
        showBar(bar.isFocusMode());
        switch (i) {
            case BarView.ACT_CHANNELS:
                if (sideOpen) closeDrawer();
                else openDrawer();
                break;
            case BarView.ACT_QUALITY:
                // 用户自己选清晰度，就别再自动切回去了；按钮名等 JS 确认后再更新
                eval("window.__tv&&__tvFastCancel&&__tvFastCancel()");
                eval("window.__tv&&__tv.qualityNext()");
                break;
            case BarView.ACT_PREV:
                switchChannel(-1);
                break;
            case BarView.ACT_PLAY:
                // 按下就报：暂停后一直挂「暂停中」，恢复播放只留几秒「播放中」
                if (!paused) {
                    pauseSticky = true;
                    osd.showHold("暂停中");
                } else {
                    pauseSticky = false;
                    osd.show(muted ? "播放中（静音）" : "播放中");
                    reshowPauseLater();
                }
                eval("window.__tv&&__tv.playPause()");
                break;
            case BarView.ACT_NEXT:
                switchChannel(1);
                break;
            case BarView.ACT_MUTE:
                // 同理：静音一直挂「静音中」，取消后只留几秒
                if (!muted) {
                    muteSticky = true;
                    osd.showHold("静音中");
                } else {
                    muteSticky = false;
                    osd.show(paused ? "已取消静音（暂停中）" : "已取消静音");
                    reshowPauseLater();
                }
                eval("window.__tv&&__tv.mute()");
                break;
            case BarView.ACT_PIP:
                enterPip();
                break;
            case BarView.ACT_FIT:
                toggleFit();
                break;
            default:
                break;
        }
    }

    /* ----------------------------- 抽屉回调 ----------------------------- */

    @Override
    public void onPickChannel(int siteIndex, String label) {
        resetDrawerTimer();
        if (siteIndex < 0) {
            osd.show("这个台暂时点不到，稍后再试");
            return;
        }
        clickChannel(siteIndex);
        closeDrawer();
    }

    @Override
    public void onToggleFav(String label) {
        resetDrawerTimer();
        boolean on = cfg.toggleFav(this, label);
        osd.show(on ? "已收藏 " + label : "已取消收藏");
        drawer.setData(new ArrayList<>(cfg.channels), new ArrayList<>(cfg.favs), chName, drawer.getTab());
        drawer.invalidate();
    }

    @Override
    public void onCloseDrawer() {
        closeDrawer();
    }

    @Override
    public void onQueryChanged(String q) {
        resetDrawerTimer();
    }

    /* ----------------------------- 按键（遥控器） ----------------------------- */

    /** 自己处理遥控器按键；返回 false 表示没管，交给系统/焦点控件 */
    boolean handleKey(KeyEvent e) {
        int code = e.getKeyCode();
        if (e.getAction() == KeyEvent.ACTION_DOWN && e.getRepeatCount() == 0) {
            if (sideOpen) {
                if (code == KeyEvent.KEYCODE_BACK) {
                    if (drawer.isSearchFocused()) {
                        drawer.clearSearchFocus();
                        drawer.focusList();
                    } else {
                        closeDrawer();
                    }
                    return true;
                }
                if (code == KeyEvent.KEYCODE_DPAD_LEFT && drawer.isSearchFocused()) {
                    drawer.clearSearchFocus();
                    drawer.focusList();
                    return true;
                }
                resetDrawerTimer();
                // 上下/OK 交给列表自己走焦点
                return false;
            }
            switch (code) {
                case KeyEvent.KEYCODE_DPAD_UP:
                    showBar(true);
                    return true;
                case KeyEvent.KEYCODE_DPAD_DOWN:
                    if (barShown()) {
                        hideBar();
                        return true;
                    }
                    showBar(true);
                    return true;
                case KeyEvent.KEYCODE_MENU:
                    openDrawer();
                    return true;
                case KeyEvent.KEYCODE_DPAD_LEFT:
                    if (barShown() && bar.isFocusMode()) bar.moveFocus(-1);
                    else switchChannel(-1);
                    return true;
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                    if (barShown() && bar.isFocusMode()) bar.moveFocus(1);
                    else switchChannel(1);
                    return true;
                case KeyEvent.KEYCODE_DPAD_CENTER:
                case KeyEvent.KEYCODE_ENTER:
                case KeyEvent.KEYCODE_NUMPAD_ENTER:
                    if (!barShown()) {
                        showBar(true);
                        return true;
                    }
                    if (bar.isFocusMode()) {
                        bar.activateFocus();
                        showBar(true);
                        return true;
                    }
                    showBar(true);
                    return true;
                case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:
                case KeyEvent.KEYCODE_HEADSETHOOK:
                    eval("window.__tv&&__tv.playPause()");
                    return true;
                case KeyEvent.KEYCODE_MEDIA_NEXT:
                    switchChannel(1);
                    return true;
                case KeyEvent.KEYCODE_MEDIA_PREVIOUS:
                    switchChannel(-1);
                    return true;
                case KeyEvent.KEYCODE_VOLUME_UP:
                    changeVolume(2);
                    return true;
                case KeyEvent.KEYCODE_VOLUME_DOWN:
                    changeVolume(-2);
                    return true;
                case KeyEvent.KEYCODE_BACK:
                    if (barShown()) {
                        hideBar();
                        return true;
                    }
                    break;
                default:
                    break;
            }
        }
        return false;
    }

    /** WebView 会先把方向键吃掉，这里先截一遍再交给它 */
    private class TvWebView extends WebView {
        TvWebView(Context c) {
            super(c);
        }

        @Override
        public boolean dispatchKeyEvent(KeyEvent event) {
            if (handleKey(event)) return true;
            return super.dispatchKeyEvent(event);
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        if (handleKey(e)) return true;
        return super.dispatchKeyEvent(e);
    }

    @Override
    protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        // 按 Home 键时能进画中画就进（视频继续播），不支持就静默返回桌面
        if (!isInPictureInPictureMode()) tryEnterPip();
    }

    @Override
    public void onBackPressed() {
        if (sideOpen) {
            closeDrawer();
            return;
        }
        if (barShown()) {
            hideBar();
            return;
        }
        super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        ui.removeCallbacksAndMessages(null);
        if (web != null) {
            web.loadUrl("about:blank");
            web.destroy();
        }
        super.onDestroy();
    }
}
