package com.tv.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.SystemClock;
import android.view.View;

/** 加载中：黑底 + 旋转圆环 + 「加载中」文字，替换网站自带的大播放键占位图 */
public class LoadingView extends View {
    private boolean loading = false;
    private String label = "加载中";
    private float angle = 0f;
    private long lastTick = 0;
    private long startedAt = 0;

    private final Paint ring = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF box = new RectF();

    public LoadingView(Context c) {
        super(c);
        setWillNotDraw(false);
        setClickable(false);
        setFocusable(false);
        setBackgroundColor(0xFF000000);
    }

    public boolean isLoading() {
        return loading;
    }

    public void setLoading(boolean on) {
        setLoading(on, "加载中");
    }

    /** label：加载中 / 缓存中… 等文案，换文案不重启计时 */
    public void setLoading(boolean on, String text) {
        if (text != null) label = text;
        if (loading == on) {
            if (on) invalidate();
            return;
        }
        loading = on;
        lastTick = 0;
        startedAt = SystemClock.uptimeMillis();
        setVisibility(on ? VISIBLE : GONE);
        if (on) invalidate();
    }

    @Override
    protected void onDraw(Canvas c) {
        if (!loading) return;
        float w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;

        c.drawColor(0xFF000000);

        long now = SystemClock.uptimeMillis();
        if (lastTick != 0) angle += (now - lastTick) * 0.55f;  // 约 285°/秒
        lastTick = now;
        if (angle > 360f) angle -= 360f;

        float cx = w * 0.5f;
        float cy = h * 0.5f - Ui.dp(16f);
        float r = Ui.dp(20f);
        float stroke = Math.max(2f, Ui.dp(3f));

        // 底环
        ring.reset();
        ring.setAntiAlias(true);
        ring.setStyle(Paint.Style.STROKE);
        ring.setStrokeWidth(stroke);
        ring.setStrokeCap(Paint.Cap.ROUND);
        ring.setColor(Ui.argb(Ui.GOLD, 0.16f));
        c.drawCircle(cx, cy, r, ring);

        // 转动的金色弧
        ring.setColor(Ui.GOLD);
        ring.setAlpha(235);
        box.set(cx - r, cy - r, cx + r, cy + r);
        c.drawArc(box, angle, 96f, false, ring);

        // 「加载中」/「缓存中…」
        Ui.textV(c, label, cx, cy + r + Ui.dp(24f), Ui.dp(13f), Ui.WARM, 0.86f, false, true);

        // 超过 8 秒给一句安抚，免得以为卡死
        if (startedAt != 0 && now - startedAt > 8000) {
            Ui.textV(c, "网络有点慢，正在继续加载…", cx, cy + r + Ui.dp(46f), Ui.dp(11f),
                    Ui.TINT, 0.55f, false, true);
        }

        postInvalidateDelayed(40);
    }
}
