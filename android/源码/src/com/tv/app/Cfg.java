package com.tv.app;

import android.content.Context;
import android.content.SharedPreferences;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;

/** 配置：站点频道清单、收藏、上次频道、清晰度。存在 SharedPreferences 里（不用注册表/文件）。 */
public final class Cfg {
    private static final String SP = "tv";

    /** 站点原始台名，顺序与站点左侧频道清单一致（索引就是点台的依据） */
    public final ArrayList<String> channels = new ArrayList<>();
    /** 收藏的台名，先进先出，最近收藏的排前面 */
    public final LinkedHashSet<String> favs = new LinkedHashSet<>();
    public String last = "";
    public String quality = "";
    /** 屏幕亮度 0~100（手势调的），默认满亮 */
    public int bright = 100;

    private static Cfg inst;

    public static synchronized Cfg get(Context ctx) {
        if (inst == null) {
            inst = new Cfg();
            inst.load(ctx.getApplicationContext());
        }
        return inst;
    }

    private void load(Context ctx) {
        SharedPreferences p = ctx.getSharedPreferences(SP, Context.MODE_PRIVATE);
        channels.clear();
        String chs = p.getString("channels", "");
        if (chs != null && !chs.isEmpty()) {
            for (String s : chs.split("\n")) {
                if (!s.trim().isEmpty()) channels.add(s.trim());
            }
        }
        favs.clear();
        String fv = p.getString("favs", "");
        if (fv != null && !fv.isEmpty()) {
            for (String s : fv.split("\n")) {
                if (!s.trim().isEmpty()) favs.add(s.trim());
            }
        }
        last = p.getString("last", "");
        quality = p.getString("quality", "");
        bright = p.getInt("bright", 100);
        if (bright < 0 || bright > 100) bright = 100;
    }

    public void save(Context ctx) {
        SharedPreferences.Editor e = ctx.getSharedPreferences(SP, Context.MODE_PRIVATE).edit();
        StringBuilder sb = new StringBuilder();
        for (String s : channels) sb.append(s).append('\n');
        e.putString("channels", sb.toString());
        StringBuilder fb = new StringBuilder();
        for (String s : favs) fb.append(s).append('\n');
        e.putString("favs", fb.toString());
        e.putString("last", last == null ? "" : last);
        e.putString("quality", quality == null ? "" : quality);
        e.putInt("bright", bright);
        e.apply();
    }

    /** 站点报上来的清单变了才写盘（避免每 3 秒一次的 chs 消息反复落盘） */
    public boolean setChannels(Context ctx, List<String> list) {
        if (list == null || list.isEmpty()) return false;
        if (list.size() == channels.size()) {
            boolean same = true;
            for (int i = 0; i < list.size(); i++) {
                if (!list.get(i).equals(channels.get(i))) { same = false; break; }
            }
            if (same) return false;
        }
        channels.clear();
        channels.addAll(list);
        // 站点清单变了：收藏和「上次看的台」里已经不存在的（比如被剔除的 VIP 台）一起清掉
        favs.retainAll(channels);
        if (last != null && !last.isEmpty() && !channels.contains(last)) last = "";
        save(ctx);
        return true;
    }

    public boolean isFav(String label) {
        return favs.contains(label);
    }

    /** 收藏/取消收藏。返回收藏后的状态 */
    public boolean toggleFav(Context ctx, String label) {
        boolean on;
        if (favs.contains(label)) {
            favs.remove(label);
            on = false;
        } else {
            ArrayList<String> tmp = new ArrayList<>(favs);
            favs.clear();
            favs.add(label);
            favs.addAll(tmp);
            on = true;
        }
        save(ctx);
        return on;
    }

    public void setLast(Context ctx, String label) {
        if (label == null) return;
        if (!label.equals(last)) {
            last = label;
            save(ctx);
        }
    }

    public void setQuality(Context ctx, String q) {
        if (q == null) return;
        if (!q.equals(quality)) {
            quality = q;
            save(ctx);
        }
    }

    /** 亮度有变化才落盘（手势滑动时会连续调用，别每帧都写盘） */
    public void setBright(Context ctx, int pct) {
        int v = Math.max(0, Math.min(100, pct));
        if (v == bright) return;
        bright = v;
        save(ctx);
    }

    /** 把站点上报的当前台名对到清单索引；对不上返回 -1 */
    public int indexOfSite(String siteName) {
        if (siteName == null) return -1;
        String key = compact(siteName);
        if (key.isEmpty()) return -1;
        for (int i = 0; i < channels.size(); i++) {
            if (compact(channels.get(i)).equals(key)) return i;
        }
        // 宽松一点：去掉横线/间隔号/时段的写法（CCTV-1 综合 ↔ CCTV1）
        String loose = chKey(siteName);
        for (int i = 0; i < channels.size(); i++) {
            if (chKey(channels.get(i)).equals(loose)) return i;
        }
        return -1;
    }

    public int indexOfLabel(String label) {
        if (label == null) return -1;
        for (int i = 0; i < channels.size(); i++) {
            if (channels.get(i).equals(label)) return i;
        }
        return -1;
    }

    static String compact(String s) {
        if (s == null) return "";
        return s.replaceAll("\\s+", "").toUpperCase();
    }

    /** 只取第一个空格前的台号，去掉横线/下划线/间隔号后统一大写 */
    static String chKey(String s) {
        if (s == null) return "";
        String head = s.trim();
        int sp = head.indexOf(' ');
        if (sp > 0) head = head.substring(0, sp);
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < head.length(); i++) {
            char c = head.charAt(i);
            if (c == '-' || c == '_' || c == '·' || c == ':' || c == '：') continue;
            sb.append(c);
        }
        return sb.toString().toUpperCase();
    }
}
