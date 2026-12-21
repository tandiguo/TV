package com.tv.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;

/** 底部悬浮「流金」控制条：10 个按钮，全部 Canvas 自绘（对齐桌面版 bar.rs 的几何与配色） */
public class BarView extends View {

    public interface Listener {
        /** 0频道 1清晰度 2上个频道 3播放/暂停 4下个频道 5静音 6画中画 7全屏 8最小化 9关闭 */
        void onBarAction(int index);
    }

    public static final int ACT_CHANNELS = 0, ACT_QUALITY = 1, ACT_PREV = 2, ACT_PLAY = 3,
            ACT_NEXT = 4, ACT_MUTE = 5, ACT_PIP = 6, ACT_FIT = 7;

    private static final float MARGIN = 14f;
    private static final float BAR_H = 52f;
    private static final float PAD = 10f;
    private static final float GAP = 8f;
    /** 8 个键：频道 / 清晰度 / 上个 / 暂停 / 下个 / 静音 / 画中画 / 铺满-正常 */
    private static final float[] BASES = {84, 104, 110, 96, 110, 92, 96, 104};
    private static final String[] LABELS = {"频道", "蓝光", "上个频道", "暂停", "下个频道", "静音", "画中画", "铺满"};
    private static final int[] ICONS = {Ui.I_GRID, Ui.I_QUALITY, Ui.I_PREV, Ui.I_PAUSE, Ui.I_NEXT,
            Ui.I_VOL, Ui.I_PIP, Ui.I_FULL};

    private final RectF barRect = new RectF();
    private final RectF[] btns = new RectF[BASES.length];
    private final RectF plate = new RectF();
    private final Paint shaderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint linePaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    private float k = 1f;
    private boolean labels = true;
    private int pressed = -1;
    private int focus = -1;
    private boolean focusMode = false;

    private boolean paused = false;
    private boolean muted = false;
    private boolean sideOpen = false;
    private boolean cover = false;  // false=正常显示（完整画面，默认）, true=铺满屏幕（等比裁剪）
    private String quality = "";

    private Listener listener;

    public BarView(Context c) {
        super(c);
        setClickable(true);
        setFocusable(false);
        for (int i = 0; i < btns.length; i++) btns[i] = new RectF();
        setBackgroundColor(0x00000000);
    }

    public void setListener(Listener l) {
        listener = l;
    }

    public void setState(boolean paused, boolean muted, String quality, boolean sideOpen) {
        boolean dirty = this.paused != paused || this.muted != muted || this.sideOpen != sideOpen
                || (quality != null && !quality.equals(this.quality));
        this.paused = paused;
        this.muted = muted;
        this.sideOpen = sideOpen;
        if (quality != null && !quality.isEmpty()) this.quality = quality;
        if (dirty) invalidate();
    }

    /** 画面填充模式：true=铺满屏幕，false=正常显示（完整画面） */
    public void setFit(boolean cover) {
        if (this.cover != cover) {
            this.cover = cover;
            invalidate();
        }
    }

    /** 只有竖屏才拆成两行；横屏（锁死横屏后就是常态）保持与桌面一致的一行 */
    private int rows() {
        int w = getWidth() > 0 ? getWidth() : Ui.screenW();
        int h = getHeight();
        if (w <= 0) return 1;
        if (w < Ui.dpi(700f) && (h <= 0 || h > w)) return 2;
        return 1;
    }

    public int barHeightPx() {
        int r = rows();
        return Math.round(Ui.dp(MARGIN * 2 + BAR_H * r + GAP * (r - 1)));
    }

    public void setFocusMode(boolean on) {
        if (focusMode != on) {
            focusMode = on;
            if (!on) focus = -1;
            else if (focus < 0) focus = 0;
            invalidate();
        }
    }

    public boolean isFocusMode() {
        return focusMode;
    }

    public void clearFocusRing() {
        focusMode = false;
        focus = -1;
        pressed = -1;
        invalidate();
    }

    /** 方向键移动焦点（D-pad） */
    public void moveFocus(int dir) {
        if (!focusMode) {
            focusMode = true;
            focus = 0;
        } else {
            focus += dir;
            if (focus < 0) focus = btns.length - 1;
            if (focus >= btns.length) focus = 0;
        }
        invalidate();
    }

    public void activateFocus() {
        if (focusMode && focus >= 0 && listener != null) listener.onBarAction(focus);
    }

    @Override
    protected void onDraw(Canvas c) {
        float w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;

        int rows = rows();
        float bh = Ui.dp(BAR_H);
        float gapY = Ui.dp(GAP);
        float left = Ui.dp(MARGIN), right = w - Ui.dp(MARGIN);
        float top = h - Ui.dp(MARGIN) - (rows * bh + (rows - 1) * gapY);
        // 圆角跟着条高走，小屏上不会变成「药丸」
        float radius = Math.min(Ui.dp(20f), bh * 0.42f);

        barRect.set(left, top + bh * (rows - 1) + gapY * (rows - 1), right, h - Ui.dp(MARGIN));
        if (rows > 1) barRect.set(left, top, right, h - Ui.dp(MARGIN));

        for (int row = 0; row < rows; row++) {
            float ry = top + row * (bh + gapY);
            if (rows > 1) {
                // 竖屏：一行 4 个等宽键，底板铺满可用宽度
                plate.set(left, ry, right, ry + bh);
                drawPlate(c, plate, radius);
                drawRowEven(c, plate, row * 4, 4, true);
            } else {
                drawSingleRow(c, left, right, ry, bh, radius);
            }
        }
    }

    /** 单行：按设备宽度算缩放，底板只包住按钮（小屏不会撑满整条屏宽） */
    private void drawSingleRow(Canvas c, float left, float right, float top, float bh, float radius) {
        float kk = fitK(left, right);
        boolean wide = kk >= 0.62f;
        float cx = (left + right) * 0.5f;
        float plateW = right - left;
        if (wide) {
            float total = 0;
            for (float b : BASES) total += b;
            float gaps = GAP * (BASES.length - 1);
            float contentW = Ui.dp(total) * Math.max(0.55f, kk) + Ui.dp(gaps);
            plateW = Math.min(plateW, contentW + Ui.dp(PAD * 2));
        }
        plate.set(cx - plateW * 0.5f, top, cx + plateW * 0.5f, top + bh);
        drawPlate(c, plate, radius);
        if (wide) {
            drawRowWide(c, plate, radius);
        } else {
            // 窄屏：一行 8 个等宽图标键，保证都点得到
            drawRowEven(c, plate, 0, BASES.length, false);
        }
    }

    /** 按桌面比例排布时能缩到多少（1 = 原尺寸） */
    private float fitK(float left, float right) {
        float total = 0;
        for (float b : BASES) total += b;
        float gaps = GAP * (BASES.length - 1);
        return Math.min(1f, (right - left - Ui.dp(PAD * 2) - Ui.dp(gaps)) / Ui.dp(total));
    }

    private float fitK(RectF r) {
        return fitK(r.left, r.right);
    }

    private void drawPlate(Canvas c, RectF r, float radius) {
        Ui.glass(c, r, radius, 0x140F08, 0.60f);
        shaderPaint.reset();
        shaderPaint.setAntiAlias(true);
        shaderPaint.setShader(new LinearGradient(0, r.top, 0, r.top + r.height() * 0.55f,
                Ui.argb(0xFFCE7A, 0.07f), Ui.argb(0xFFCE7A, 0f), Shader.TileMode.CLAMP));
        c.drawRoundRect(r, radius, radius, shaderPaint);
        shaderPaint.setShader(null);
        Ui.stroke(c, new RectF(r.left + 0.5f, r.top + 0.5f, r.right - 0.5f, r.bottom - 0.5f), radius,
                Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, 0.40f);
    }

    /** 宽屏：完全按桌面版的比例宽度排布，整条居中 */
    private void drawRowWide(Canvas c, RectF r, float radius) {
        float total = 0;
        for (float b : BASES) total += b;
        float gaps = GAP * (BASES.length - 1);
        float avail = r.width();
        k = fitK(r);
        if (k < 0.55f) k = 0.55f;
        labels = k >= 0.62f;

        float bh = r.height();
        float ibh = bh - Ui.dp(14f);
        float irad = ibh * 0.30f;
        float fontPx = Ui.dp(14f) * Math.max(0.62f, k);
        float isz = Ui.dp(16f) * Math.max(0.62f, k);
        float cy = r.centerY();

        // 先算总宽，再整体居中
        float used = 0;
        for (int i = 0; i < BASES.length; i++) used += Ui.dp(BASES[i]) * k;
        used += Ui.dp(GAP) * (BASES.length - 1);
        float x = r.centerX() - used * 0.5f;
        for (int i = 0; i < BASES.length; i++) {
            float bw = Ui.dp(BASES[i]) * k;
            btns[i].set(x, cy - ibh * 0.5f, x + bw, cy + ibh * 0.5f);
            x += bw + Ui.dp(GAP);
            drawButton(c, i, btns[i], irad, fontPx, isz);
        }
    }

    /** 等宽排布：一行 per 个按钮，按可用宽度均分 */
    private void drawRowEven(Canvas c, RectF r, int first, int per, boolean withLabel) {
        labels = withLabel;
        float avail = r.width() - Ui.dp(PAD * 2);
        float cell = (avail - Ui.dp(GAP) * (per - 1)) / per;
        float ibh = r.height() - Ui.dp(14f);
        float irad = ibh * 0.30f;
        float cy = r.centerY();
        float fontPx = withLabel ? Ui.dp(11f) : Ui.dp(10f);
        float isz = withLabel ? Ui.dp(14f) : Ui.dp(15f);
        float x = r.left + Ui.dp(PAD);
        for (int i = first; i < first + per && i < btns.length; i++) {
            btns[i].set(x, cy - ibh * 0.5f, x + cell, cy + ibh * 0.5f);
            x += cell + Ui.dp(GAP);
            drawButton(c, i, btns[i], irad, fontPx, isz);
        }
    }

    private void drawButton(Canvas c, int i, RectF r, float irad, float fontPx, float isz) {
        boolean active = (i == ACT_PLAY && paused) || (i == ACT_MUTE && muted)
                || (i == ACT_CHANNELS && sideOpen);
        boolean hot = focusMode && focus == i;
        boolean hovering = pressed == i;
        float fillA = active ? 0.26f : (hovering || hot) ? 0.14f : 0.07f;
        float strokeA = active ? 0.62f : (hovering || hot) ? 0.36f : 0.18f;
        int tint = active ? Ui.GOLD : Ui.TINT;
        Ui.glass(c, r, irad, tint, fillA);
        Ui.stroke(c, new RectF(r.left + 0.5f, r.top + 0.5f, r.right - 0.5f, r.bottom - 0.5f), irad,
                Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, strokeA);
        if (hot) {
            Ui.stroke(c, new RectF(r.left + 1f, r.top + 1f, r.right - 1f, r.bottom - 1f), irad,
                    Math.max(1.5f, Ui.dp(1.6f)), Ui.GOLD, 0.85f);
        }

        int icon = ICONS[i];
        String label = LABELS[i];
        if (i == ACT_PLAY && paused) {
            icon = Ui.I_PLAY;
            label = "播放";
        }
        if (i == ACT_MUTE && muted) {
            icon = Ui.I_VOL_OFF;
            label = "取消静音";
        }
        if (i == ACT_QUALITY && quality != null && !quality.isEmpty()) label = quality;
        if (i == ACT_FIT) {
            label = cover ? "铺满" : "正常";
        }

        float cy = r.centerY();
        int col = active ? Ui.GOLD : Ui.WARM;
        if (!labels) {
            Ui.icon(c, icon, r.centerX(), cy, isz * 1.25f, col, 0.96f);
            return;
        }
        float tw = Ui.textWidth(label, fontPx, active);
        float gapIT = Ui.dp(6f);
        float contentW = isz + gapIT + tw;
        if (contentW > r.width() - Ui.dp(10f)) {
            // 太窄就只画图标，避免文字被裁
            Ui.icon(c, icon, r.centerX(), cy, isz * 1.25f, col, 0.96f);
            return;
        }
        float cxIcon = r.centerX() - contentW * 0.5f + isz * 0.5f;
        float cxText = r.centerX() - contentW * 0.5f + isz + gapIT;
        Ui.icon(c, icon, cxIcon, cy, isz, col, 0.96f);
        // 文字按视觉中心对齐图标中心，图标与文字不会再一高一低
        Ui.textV(c, label, cxText, cy, fontPx, col, 1f, active, false);
    }

    /** 找到触点所在的按钮；不在条上返回 -1 */
    private int hit(float x, float y) {
        if (!barRect.contains(x, y)) return -1;
        for (int i = 0; i < btns.length; i++) {
            if (btns[i].width() > 0 && btns[i].contains(x, y)) return i;
        }
        return -1;
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                pressed = hit(e.getX(), e.getY());
                focusMode = false;
                focus = -1;
                invalidate();
                // 点在条外就不吃这次事件，让下面的网页/画面拿到
                return barRect.contains(e.getX(), e.getY());
            case MotionEvent.ACTION_MOVE:
                if (pressed >= 0 && hit(e.getX(), e.getY()) != pressed) {
                    pressed = hit(e.getX(), e.getY());
                    invalidate();
                }
                return pressed >= 0;
            case MotionEvent.ACTION_UP: {
                int i = hit(e.getX(), e.getY());
                int was = pressed;
                pressed = -1;
                invalidate();
                if (i >= 0 && i == was && listener != null) listener.onBarAction(i);
                return was >= 0;
            }
            case MotionEvent.ACTION_CANCEL:
                pressed = -1;
                invalidate();
                return true;
            default:
                return super.onTouchEvent(e);
        }
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
            moveFocus(-1);
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_RIGHT) {
            moveFocus(1);
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_CENTER || keyCode == KeyEvent.KEYCODE_ENTER) {
            activateFocus();
            return true;
        }
        return super.onKeyDown(keyCode, event);
    }
}
