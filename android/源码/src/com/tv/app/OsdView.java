package com.tv.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.SystemClock;
import android.view.View;

/** 提示气泡 / 音量条（对齐桌面版 osd.rs 的观感） */
public class OsdView extends View {
    private String msg = "";
    private long msgUntil = 0;
    private int vol = -1;
    /** 提示条类型：0 = 音量，1 = 亮度 */
    private int lvlKind = 0;
    private long volUntil = 0;
    private int bottomOffsetPx = 0;
    private final Paint shaderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    public OsdView(Context c) {
        super(c);
        setWillNotDraw(false);
        setClickable(false);
        setFocusable(false);
    }

    public void setBottomOffset(int px) {
        bottomOffsetPx = px;
    }

    /** 提示气泡默认停留时间：动作做完之后再留几秒，别一闪就没 */
    public static final long HOLD_MS = 3200;
    /** 动作还没做完时的占位值（4 小时后自然失效，实际靠 release 收尾） */
    private static final long FOREVER = 4L * 60 * 60 * 1000;

    public void show(String text) {
        show(text, HOLD_MS);
    }

    public void show(String text, long holdMs) {
        msg = text == null ? "" : text;
        msgUntil = SystemClock.uptimeMillis() + Math.max(0, holdMs);
        invalidate();
    }

    /** 动作进行中：气泡先挂着不消失，等动作完成后再 release */
    public void showHold(String text) {
        show(text, FOREVER);
    }

    /** 动作完成：从现在起再留 holdMs 毫秒才消失 */
    public void release(long holdMs) {
        if (msg == null || msg.isEmpty()) return;
        msgUntil = SystemClock.uptimeMillis() + Math.max(0, holdMs);
        invalidate();
    }

    public boolean isShowing() {
        return !msg.isEmpty() && SystemClock.uptimeMillis() < msgUntil;
    }

    public void showVolume(int pct) {
        showLevel(0, pct);
    }

    /** 提示条：音量/亮度共用同一条，都在气泡那个位置，样式一致 */
    public void showLevel(int kind, int pct) {
        lvlKind = kind;
        vol = Math.max(0, Math.min(100, pct));
        volUntil = SystemClock.uptimeMillis() + 1800;
        invalidate();
    }

    /** 气泡底板：与控制条底板完全同一套（半透明玻璃 + 顶部微光 + 金边），不再用更厚的暗色底 */
    private void drawPlate(Canvas c, RectF r, float rad) {
        Ui.glass(c, r, rad, 0x140F08, 0.60f);
        shaderPaint.reset();
        shaderPaint.setAntiAlias(true);
        shaderPaint.setShader(new LinearGradient(0, r.top, 0, r.top + r.height() * 0.55f,
                Ui.argb(0xFFCE7A, 0.07f), Ui.argb(0xFFCE7A, 0f), Shader.TileMode.CLAMP));
        c.drawRoundRect(r, rad, rad, shaderPaint);
        shaderPaint.setShader(null);
        Ui.stroke(c, new RectF(r.left + 0.5f, r.top + 0.5f, r.right - 0.5f, r.bottom - 0.5f), rad,
                Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, 0.40f);
    }

    @Override
    protected void onDraw(Canvas c) {
        long now = SystemClock.uptimeMillis();
        boolean msgOn = now < msgUntil && !msg.isEmpty();
        boolean volOn = now < volUntil && vol >= 0;
        if (!msgOn && !volOn) return;

        float cx = getWidth() * 0.5f;
        float cy = getHeight() - bottomOffsetPx - Ui.dp(60f);

        if (msgOn) {
            float font = Ui.dp(14f);
            float tw = Ui.textWidth(msg, font, false);
            float w = tw + Ui.dp(36f);
            float h = Ui.dp(40f);
            RectF r = new RectF(cx - w * 0.5f, cy - h * 0.5f, cx + w * 0.5f, cy + h * 0.5f);
            float rad = Math.min(Ui.dp(14f), h * 0.5f);
            drawPlate(c, r, rad);
            // 文字按视觉中心居中，气泡里上下左右都对齐
            Ui.textV(c, msg, cx, cy, font, Ui.WARM, 1f, false, true);
        }

        if (volOn) {
            float w = Ui.dp(200f);
            float h = Ui.dp(6f);
            float y = cy + (msgOn ? Ui.dp(34f) : 0);
            RectF track = new RectF(cx - w * 0.5f, y - h * 0.5f, cx + w * 0.5f, y + h * 0.5f);
            Ui.glass(c, track, h * 0.5f, 0xFFFFFF, 0.14f);
            float fillW = w * (vol / 100f);
            if (fillW > 0) {
                RectF fill = new RectF(cx - w * 0.5f, y - h * 0.5f, cx - w * 0.5f + fillW, y + h * 0.5f);
                Ui.glass(c, fill, h * 0.5f, Ui.GOLD, 0.95f);
            }
            // 亮度条：轨道上方先画一条更细的刻度感的暖光，和音量条区分开
            if (lvlKind == 1) {
                RectF glow = new RectF(cx - w * 0.5f, y - h * 0.5f, cx + w * 0.5f, y + h * 0.5f);
                Ui.stroke(c, glow, h * 0.5f, Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, 0.35f);
            }
            String s = (lvlKind == 1 ? "亮度 " : "音量 ") + vol + "%";
            Ui.textV(c, s, cx, y + Ui.dp(18f), Ui.dp(11f), Ui.WARM, 0.75f, false, true);
        }

        postInvalidateDelayed(80);
    }
}
