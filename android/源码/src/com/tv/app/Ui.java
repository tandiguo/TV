package com.tv.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;

/** 画布工具：dp 换算、流金配色、玻璃圆角、文字、图标。全部自绘，不用图片资源。 */
public final class Ui {
    /** 流金色（描边/选中态） */
    public static final int GOLD = 0xFFF6C758;
    public static final int WARM = 0xFFFFF4DE;
    public static final int WARM2 = 0xFFFFF5E2;
    public static final int TINT = 0xFFFFECC4;

    public static final int I_GRID = 0, I_QUALITY = 1, I_PREV = 2, I_PLAY = 3, I_PAUSE = 4,
            I_NEXT = 5, I_VOL = 6, I_VOL_OFF = 7, I_PIP = 8, I_FULL = 9, I_MIN = 10,
            I_CLOSE = 11, I_STAR = 12, I_STAR_ON = 13, I_LIST = 14, I_SEARCH = 15;

    private Ui() {
    }

    private static float density = 0f;
    private static int screenW = 0;
    private static int screenH = 0;
    /** 自适应缩放：以「短边 720dp」为参考（电视/盒子的标准尺寸），小屏手机整体缩小，大平板略放大 */
    private static float scale = 1f;

    public static void init(Context ctx) {
        density = ctx.getResources().getDisplayMetrics().density;
        int w = ctx.getResources().getDisplayMetrics().widthPixels;
        int h = ctx.getResources().getDisplayMetrics().heightPixels;
        // App 锁横屏：创建时拿到的可能还是竖屏尺寸，这里统一按「长边=宽」取，避免抽屉/控制条算错
        if (w < h) {
            int t = w;
            w = h;
            h = t;
        }
        screenW = w;
        screenH = h;
        if (density <= 0f) density = 1f;
        float wdp = screenW / density;
        float hdp = screenH / density;
        float shortSide = Math.min(wdp, hdp);
        scale = Math.max(0.72f, Math.min(1.18f, shortSide / 720f));
    }

    /** 屏幕宽度像素（用于判断窄屏要不要把控制条拆两行） */
    public static int screenW() {
        return screenW;
    }

    public static int screenH() {
        return screenH;
    }

    /** 当前自适应系数（1 = 720dp 短边的电视基准） */
    public static float scale() {
        return scale;
    }

    /** 屏幕宽度（dp，受缩放前） */
    public static float screenWdp() {
        return density > 0 ? screenW / density : 0;
    }

    /** 屏幕高度（dp，受缩放前） */
    public static float screenHdp() {
        return density > 0 ? screenH / density : 0;
    }

    public static float dp(float v) {
        if (density == 0f) return v;
        return v * density * scale;
    }

    public static int dpi(float v) {
        return Math.round(dp(v));
    }

    private static final Paint P = new Paint(Paint.ANTI_ALIAS_FLAG);

    public static void resetPaint() {
        P.reset();
        P.setAntiAlias(true);
        P.setDither(true);
    }

    /** 带透明度的纯色（alpha 0~1） */
    public static int argb(int rgb, float alpha) {
        int a = Math.round(Math.max(0f, Math.min(1f, alpha)) * 255f);
        return (a << 24) | (rgb & 0x00FFFFFF);
    }

    public static void glass(Canvas c, RectF r, float radius, int rgb, float alpha) {
        resetPaint();
        P.setStyle(Paint.Style.FILL);
        P.setColor(argb(rgb, alpha));
        c.drawRoundRect(r, radius, radius, P);
    }

    public static void stroke(Canvas c, RectF r, float radius, float width, int rgb, float alpha) {
        resetPaint();
        P.setStyle(Paint.Style.STROKE);
        P.setStrokeWidth(width);
        P.setColor(argb(rgb, alpha));
        c.drawRoundRect(r, radius, radius, P);
    }

    /** 圆角矩形路径（用于裁剪） */
    public static Path roundPath(RectF r, float radius) {
        Path p = new Path();
        p.addRoundRect(r, radius, radius, Path.Direction.CW);
        return p;
    }

    private static final Paint TP = new Paint(Paint.ANTI_ALIAS_FLAG);
    private static Typeface tfReg, tfBold;

    private static void ensureTypeface() {
        if (tfReg == null) {
            tfReg = Typeface.create("sans-serif", Typeface.NORMAL);
            tfBold = Typeface.create("sans-serif-medium", Typeface.BOLD);
        }
    }

    public static void text(Canvas c, String s, float x, float y, float sizePx, int color,
                            float alpha, boolean bold, boolean center) {
        if (s == null || s.isEmpty()) return;
        ensureTypeface();
        TP.reset();
        TP.setAntiAlias(true);
        TP.setDither(true);
        TP.setTextSize(sizePx);
        TP.setTypeface(bold ? tfBold : tfReg);
        TP.setColor(color);
        TP.setAlpha(Math.round(Math.max(0f, Math.min(1f, alpha)) * 255f));
        TP.setTextAlign(center ? Paint.Align.CENTER : Paint.Align.LEFT);
        c.drawText(s, x, y + sizePx * 0.36f, TP);
    }

    /** 以「视觉垂直中心 cy」为基准画文字：用字体度量反推基线，图标与文字能真正居中对齐 */
    public static void textV(Canvas c, String s, float x, float cy, float sizePx, int color,
                             float alpha, boolean bold, boolean center) {
        if (s == null || s.isEmpty()) return;
        ensureTypeface();
        TP.reset();
        TP.setAntiAlias(true);
        TP.setDither(true);
        TP.setTextSize(sizePx);
        TP.setTypeface(bold ? tfBold : tfReg);
        TP.setColor(color);
        TP.setAlpha(Math.round(Math.max(0f, Math.min(1f, alpha)) * 255f));
        TP.setTextAlign(center ? Paint.Align.CENTER : Paint.Align.LEFT);
        Paint.FontMetrics fm = TP.getFontMetrics();
        c.drawText(s, x, cy - (fm.ascent + fm.descent) * 0.5f, TP);
    }

    /** 文字在给定字号下的视觉高度（ascent 到 descent） */
    public static float textHeight(float sizePx) {
        ensureTypeface();
        TP.reset();
        TP.setAntiAlias(true);
        TP.setTextSize(sizePx);
        TP.setTypeface(tfReg);
        Paint.FontMetrics fm = TP.getFontMetrics();
        return fm.descent - fm.ascent;
    }

    private static float textW(String s, float sizePx, boolean bold) {
        if (s == null || s.isEmpty()) return 0f;
        if (tfReg == null) {
            tfReg = Typeface.create("sans-serif", Typeface.NORMAL);
            tfBold = Typeface.create("sans-serif-medium", Typeface.BOLD);
        }
        TP.reset();
        TP.setAntiAlias(true);
        TP.setTextSize(sizePx);
        TP.setTypeface(bold ? tfBold : tfReg);
        return TP.measureText(s);
    }

    public static float textWidth(String s, float sizePx, boolean bold) {
        return textW(s, sizePx, bold);
    }

    /** 台标简称：CCTV-1 → 1；CCTV5+ → 5+；湖南卫视 → 湖南 */
    public static String badgeText(String label) {
        if (label == null) return "";
        if (label.startsWith("CCTV-")) {
            String rest = label.substring(5).trim();
            int sp = rest.indexOf(' ');
            return sp > 0 ? rest.substring(0, sp) : rest;
        }
        if (label.startsWith("CCTV")) {
            String r = label.substring(4);
            StringBuilder d = new StringBuilder();
            for (int i = 0; i < r.length(); i++) {
                char ch = r.charAt(i);
                if (Character.isDigit(ch) || ch == '+') d.append(ch);
                else break;
            }
            if (d.length() > 0) return "C" + d;
            return "CG";
        }
        return label.length() >= 2 ? label.substring(0, 2) : label;
    }

    /** 台标底色：按台名散列色相，各家台自己的颜色 */
    public static int badgeColor(String label) {
        int hsh = 0x811C9DC5;
        if (label != null) {
            for (int i = 0; i < label.length(); i++) {
                hsh = (hsh ^ (label.charAt(i) & 0xFF)) * 16777619;
            }
        }
        float hue = Math.abs(hsh) % 360;
        return hsv(hue, 0.62f, 0.72f);
    }

    public static int hsv(float h, float s, float v) {
        float c = v * s;
        float hp = h / 60f;
        float x = c * (1f - Math.abs((hp % 2f) - 1f));
        float r, g, b;
        int i = (int) hp;
        switch (i) {
            case 0: r = c; g = x; b = 0; break;
            case 1: r = x; g = c; b = 0; break;
            case 2: r = 0; g = c; b = x; break;
            case 3: r = 0; g = x; b = c; break;
            case 4: r = x; g = 0; b = c; break;
            default: r = c; g = 0; b = x; break;
        }
        float m = v - c;
        int ri = clamp255((r + m) * 255f), gi = clamp255((g + m) * 255f), bi = clamp255((b + m) * 255f);
        return Color.rgb(ri, gi, bi);
    }

    private static int clamp255(float f) {
        if (f < 0) return 0;
        if (f > 255) return 255;
        return Math.round(f);
    }

    /* --------------------------- 图标 --------------------------- */

    private static final Paint IP = new Paint(Paint.ANTI_ALIAS_FLAG);
    private static final Path PATH = new Path();

    public static void icon(Canvas c, int kind, float cx, float cy, float size, int color, float alpha) {
        float h = size * 0.5f;
        IP.reset();
        IP.setAntiAlias(true);
        IP.setDither(true);
        IP.setColor(color);
        IP.setAlpha(Math.round(Math.max(0f, Math.min(1f, alpha)) * 255f));
        IP.setStrokeWidth(Math.max(1.2f, size * 0.105f));
        IP.setStrokeCap(Paint.Cap.ROUND);
        IP.setStrokeJoin(Paint.Join.ROUND);
        IP.setStyle(Paint.Style.STROKE);

        switch (kind) {
            case I_GRID:
                IP.setStyle(Paint.Style.FILL);
                for (int ox = -1; ox <= 1; ox += 2) {
                    for (int oy = -1; oy <= 1; oy += 2) {
                        c.drawCircle(cx + ox * size * 0.24f, cy + oy * size * 0.24f, size * 0.13f, IP);
                    }
                }
                break;
            case I_QUALITY:
                IP.setStyle(Paint.Style.FILL);
                {
                    float bw = size * 0.20f;
                    float base = cy + h * 0.62f;
                    c.drawRect(cx - size * 0.36f, base - size * 0.44f, cx - size * 0.36f + bw, base, IP);
                    c.drawRect(cx - bw * 0.5f, base - size * 0.70f, cx + bw * 0.5f, base, IP);
                    c.drawRect(cx + size * 0.36f - bw, base - size * 0.94f, cx + size * 0.36f, base, IP);
                }
                break;
            case I_PREV:
                IP.setStyle(Paint.Style.FILL);
                PATH.reset();
                PATH.moveTo(cx - size * 0.24f, cy);
                PATH.lineTo(cx + size * 0.30f, cy - size * 0.38f);
                PATH.lineTo(cx + size * 0.30f, cy + size * 0.38f);
                PATH.close();
                c.drawPath(PATH, IP);
                c.drawRect(cx - size * 0.44f, cy - size * 0.38f, cx - size * 0.31f, cy + size * 0.38f, IP);
                break;
            case I_PLAY:
                IP.setStyle(Paint.Style.FILL);
                PATH.reset();
                PATH.moveTo(cx - size * 0.26f, cy - size * 0.40f);
                PATH.lineTo(cx + size * 0.34f, cy);
                PATH.lineTo(cx - size * 0.26f, cy + size * 0.40f);
                PATH.close();
                c.drawPath(PATH, IP);
                break;
            case I_PAUSE:
                IP.setStyle(Paint.Style.FILL);
                c.drawRect(cx - size * 0.26f, cy - size * 0.38f, cx - size * 0.06f, cy + size * 0.38f, IP);
                c.drawRect(cx + size * 0.06f, cy - size * 0.38f, cx + size * 0.26f, cy + size * 0.38f, IP);
                break;
            case I_NEXT:
                IP.setStyle(Paint.Style.FILL);
                PATH.reset();
                PATH.moveTo(cx + size * 0.24f, cy);
                PATH.lineTo(cx - size * 0.30f, cy - size * 0.38f);
                PATH.lineTo(cx - size * 0.30f, cy + size * 0.38f);
                PATH.close();
                c.drawPath(PATH, IP);
                c.drawRect(cx + size * 0.31f, cy - size * 0.38f, cx + size * 0.44f, cy + size * 0.38f, IP);
                break;
            case I_VOL:
            case I_VOL_OFF:
                IP.setStyle(Paint.Style.FILL);
                PATH.reset();
                PATH.moveTo(cx - size * 0.42f, cy - size * 0.20f);
                PATH.lineTo(cx - size * 0.22f, cy - size * 0.20f);
                PATH.lineTo(cx + size * 0.06f, cy - size * 0.46f);
                PATH.lineTo(cx + size * 0.06f, cy + size * 0.46f);
                PATH.lineTo(cx - size * 0.22f, cy + size * 0.20f);
                PATH.lineTo(cx - size * 0.42f, cy + size * 0.20f);
                PATH.close();
                c.drawPath(PATH, IP);
                IP.setStyle(Paint.Style.STROKE);
                if (kind == I_VOL) {
                    RectF a1 = new RectF(cx - size * 0.12f, cy - size * 0.30f, cx + size * 0.38f, cy + size * 0.30f);
                    c.drawArc(a1, -55f, 110f, false, IP);
                    RectF a2 = new RectF(cx - size * 0.12f, cy - size * 0.52f, cx + size * 0.74f, cy + size * 0.52f);
                    c.drawArc(a2, -48f, 96f, false, IP);
                } else {
                    c.drawLine(cx + size * 0.20f, cy - size * 0.26f, cx + size * 0.56f, cy + size * 0.26f, IP);
                    c.drawLine(cx + size * 0.56f, cy - size * 0.26f, cx + size * 0.20f, cy + size * 0.26f, IP);
                }
                break;
            case I_PIP:
                c.drawRect(cx - size * 0.44f, cy - size * 0.34f, cx + size * 0.44f, cy + size * 0.34f, IP);
                IP.setStyle(Paint.Style.FILL);
                c.drawRect(cx + size * 0.02f, cy + size * 0.02f, cx + size * 0.38f, cy + size * 0.28f, IP);
                break;
            case I_FULL:
                {
                    float L = size * 0.42f, l = size * 0.20f;
                    c.drawLine(cx - L, cy - L, cx - L + l, cy - L, IP);
                    c.drawLine(cx - L, cy - L, cx - L, cy - L + l, IP);
                    c.drawLine(cx + L, cy - L, cx + L - l, cy - L, IP);
                    c.drawLine(cx + L, cy - L, cx + L, cy - L + l, IP);
                    c.drawLine(cx - L, cy + L, cx - L + l, cy + L, IP);
                    c.drawLine(cx - L, cy + L, cx - L, cy + L - l, IP);
                    c.drawLine(cx + L, cy + L, cx + L - l, cy + L, IP);
                    c.drawLine(cx + L, cy + L, cx + L, cy + L - l, IP);
                }
                break;
            case I_MIN:
                c.drawLine(cx - size * 0.40f, cy, cx + size * 0.40f, cy, IP);
                break;
            case I_CLOSE:
                c.drawLine(cx - size * 0.30f, cy - size * 0.30f, cx + size * 0.30f, cy + size * 0.30f, IP);
                c.drawLine(cx + size * 0.30f, cy - size * 0.30f, cx - size * 0.30f, cy + size * 0.30f, IP);
                break;
            case I_STAR:
            case I_STAR_ON:
                starPath(cx, cy, size * 0.46f);
                if (kind == I_STAR_ON) {
                    IP.setStyle(Paint.Style.FILL);
                } else {
                    IP.setStyle(Paint.Style.STROKE);
                    IP.setStrokeWidth(Math.max(1.1f, size * 0.09f));
                }
                c.drawPath(PATH, IP);
                break;
            case I_LIST:
                IP.setStyle(Paint.Style.FILL);
                for (int i = -1; i <= 1; i++) {
                    float y = cy + i * size * 0.30f;
                    c.drawCircle(cx - size * 0.36f, y, size * 0.075f, IP);
                    c.drawRect(cx - size * 0.18f, y - size * 0.05f, cx + size * 0.38f, y + size * 0.05f, IP);
                }
                break;
            case I_SEARCH:
                c.drawCircle(cx - size * 0.06f, cy - size * 0.06f, size * 0.30f, IP);
                c.drawLine(cx + size * 0.16f, cy + size * 0.16f, cx + size * 0.40f, cy + size * 0.40f, IP);
                break;
            default:
                break;
        }
    }

    private static void starPath(float cx, float cy, float r) {
        PATH.reset();
        for (int i = 0; i < 10; i++) {
            double ang = -Math.PI / 2 + i * Math.PI / 5;
            float rr = (i % 2 == 0) ? r : r * 0.45f;
            float x = (float) (cx + Math.cos(ang) * rr);
            float y = (float) (cy + Math.sin(ang) * rr);
            if (i == 0) PATH.moveTo(x, y);
            else PATH.lineTo(x, y);
        }
        PATH.close();
    }

    /** 拼音首字母（覆盖频道名常见字），用于搜索 */
    public static String initials(String label) {
        if (label == null) return "";
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < label.length(); i++) {
            char c = label.charAt(i);
            if (c < 128) {
                if (Character.isLetterOrDigit(c)) sb.append(Character.toLowerCase(c));
                continue;
            }
            char p = Py.of(c);
            if (p != 0) sb.append(p);
        }
        return sb.toString();
    }

    public static boolean match(String label, String q) {
        if (q == null || q.isEmpty()) return true;
        String lq = q.toLowerCase();
        if (label != null && label.toLowerCase().contains(lq)) return true;
        return initials(label).contains(lq);
    }
}
