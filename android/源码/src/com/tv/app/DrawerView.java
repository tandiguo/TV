package com.tv.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.RectF;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ListView;

import java.util.ArrayList;
import java.util.List;

/** 左侧频道抽屉：玻璃面板 + 标题 + 搜索框（真 EditText，输入法自然跟随）+ 页签 + 频道列表 */
public class DrawerView extends FrameLayout {

    public interface Listener {
        void onPickChannel(int siteIndex, String label);

        void onToggleFav(String label);

        void onCloseDrawer();

        void onQueryChanged(String q);
    }

    private static final float SIDE_W = 320f;
    private static final float PAD = 14f;

    private final RectF closeRect = new RectF();
    private final RectF tabAll = new RectF();
    private final RectF tabFav = new RectF();
    private final RectF searchRect = new RectF();

    private EditText search;
    private ListView list;
    private Adapter adapter;

    private int tab = 0;                 // 0 频道 1 收藏
    private String query = "";
    private String curLabel = "";
    private Listener listener;
    private List<String> allChannels = new ArrayList<>();
    private List<String> favs = new ArrayList<>();
    private final List<Row> rows = new ArrayList<>();

    private static class Row {
        String label;
        int siteIndex;
        boolean fav;
        boolean current;
    }

    public DrawerView(Context c) {
        super(c);
        setWillNotDraw(false);
        setBackgroundColor(0x00000000);
        setClickable(true);

        search = new EditText(c);
        search.setSingleLine(true);
        search.setBackground(null);
        search.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, Ui.dp(12f));
        search.setHint("搜索频道");
        search.setTextColor(Ui.WARM);
        search.setHintTextColor(Ui.argb(Ui.WARM, 0.48f));
        search.setPadding(Ui.dpi(30f), 0, Ui.dpi(26f), 0);
        search.setGravity(Gravity.CENTER_VERTICAL);
        // 横屏时别让输入法把整屏换成全屏编辑框（IME_FLAG_NO_EXTRACT_UI / NO_FULLSCREEN）
        search.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH
                | android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI
                | android.view.inputmethod.EditorInfo.IME_FLAG_NO_FULLSCREEN);
        search.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int a, int b, int c) {
            }

            @Override
            public void onTextChanged(CharSequence s, int a, int b, int c) {
            }

            @Override
            public void afterTextChanged(Editable s) {
                query = s.toString();
                rebuild();
                if (listener != null) listener.onQueryChanged(query);
            }
        });
        FrameLayout.LayoutParams slp = new FrameLayout.LayoutParams(
                LayoutParams.MATCH_PARENT, Ui.dpi(36f));
        slp.leftMargin = Ui.dpi(PAD + 46f);
        slp.rightMargin = Ui.dpi(PAD + 30f);
        slp.topMargin = Ui.dpi(12f);
        addView(search, slp);

        list = new ListView(c);
        list.setBackgroundColor(0x00000000);
        list.setCacheColorHint(0x00000000);
        list.setDivider(null);
        list.setDividerHeight(Ui.dpi(5f));
        list.setVerticalScrollBarEnabled(false);
        list.setOverScrollMode(View.OVER_SCROLL_NEVER);
        list.setSelector(new android.graphics.drawable.ColorDrawable(0x00000000));
        list.setItemsCanFocus(true);
        list.setFocusable(true);
        list.setFocusableInTouchMode(true);
        list.setDescendantFocusability(ViewGroup.FOCUS_AFTER_DESCENDANTS);
        adapter = new Adapter();
        list.setAdapter(adapter);
        FrameLayout.LayoutParams llp = new FrameLayout.LayoutParams(
                LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT);
        llp.leftMargin = Ui.dpi(PAD);
        llp.rightMargin = Ui.dpi(PAD);
        llp.topMargin = Ui.dpi(126f);
        llp.bottomMargin = Ui.dpi(10f);
        addView(list, llp);
    }

    public void setListener(Listener l) {
        listener = l;
    }

    public boolean isSearchFocused() {
        return search.hasFocus();
    }

    public void clearSearchFocus() {
        search.clearFocus();
    }

    public void focusList() {
        search.clearFocus();
        list.requestFocus();
    }

    /** 抽屉宽度：按屏幕宽度的 34% 取，最窄 240dp、最宽 360dp，手机上不会挤掉画面、电视上也不会太宽 */
    public int drawerWidthPx() {
        int want = Math.round(Ui.screenW() * 0.34f);
        return Math.max(Ui.dpi(240f), Math.min(Ui.dpi(360f), want));
    }

    /** 同步数据：站点清单、收藏、当前台 */
    public void setData(List<String> channels, List<String> favList, String current, int tab) {
        this.allChannels = channels == null ? new ArrayList<String>() : new ArrayList<>(channels);
        this.favs = favList == null ? new ArrayList<String>() : new ArrayList<>(favList);
        this.curLabel = current == null ? "" : current;
        this.tab = tab;
        rebuild();
    }

    public void setTab(int t) {
        if (tab != t) {
            tab = t;
            list.setSelection(0);
            rebuild();
        }
    }

    public int getTab() {
        return tab;
    }

    private void rebuild() {
        rows.clear();
        List<String> src = tab == 1 ? favs : allChannels;
        for (String label : src) {
            if (!Ui.match(label, query)) continue;
            Row r = new Row();
            r.label = label;
            r.siteIndex = allChannels.indexOf(label);
            r.fav = favs.contains(label);
            r.current = !curLabel.isEmpty() && Cfg.compact(label).equals(Cfg.compact(curLabel));
            rows.add(r);
        }
        adapter.notifyDataSetChanged();
        invalidate();
    }

    /** 打开抽屉时定位到正在播的那台 */
    public void scrollToCurrent() {
        for (int i = 0; i < rows.size(); i++) {
            if (rows.get(i).current) {
                final int pos = i;
                list.post(new Runnable() {
                    @Override
                    public void run() {
                        list.setSelection(Math.max(0, pos - 3));
                    }
                });
                return;
            }
        }
    }

    @Override
    protected void onDraw(Canvas c) {
        int w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;
        RectF body = new RectF(0, 0, w, h);
        float rad = Ui.dp(24f);
        // 面板要压得住画面：深色高不透明，文字才看得清
        Ui.glass(c, body, rad, 0x120E08, 0.90f);
        android.graphics.Paint gp = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        gp.setShader(new android.graphics.LinearGradient(0, 0, 0, h * 0.45f,
                Ui.argb(0xFFCE7A, 0.07f), Ui.argb(0xFFCE7A, 0f), android.graphics.Shader.TileMode.CLAMP));
        c.drawRoundRect(body, rad, rad, gp);
        Ui.stroke(c, new RectF(0.5f, 0.5f, w - 0.5f, h - 0.5f), rad, Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, 0.40f);

        int pad = Ui.dpi(PAD);
        // 标题：垂直中心对齐搜索框中心
        Ui.textV(c, "频道", pad, Ui.dp(30f), Ui.dp(16f), Ui.GOLD, 1f, true, false);

        // 关闭圆钮
        float d = Ui.dp(30f);
        closeRect.set(w - pad - d, Ui.dp(12f), w - pad, Ui.dp(12f) + d);
        Ui.glass(c, closeRect, d * 0.5f, Ui.GOLD, 0.07f);
        Ui.stroke(c, closeRect, d * 0.5f, Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, 0.38f);
        Ui.icon(c, Ui.I_CLOSE, closeRect.centerX(), closeRect.centerY(), Ui.dp(11f), Ui.WARM, 0.95f);

        // 搜索框（EditText 透明，框自己画）
        int sx = pad + Ui.dpi(46f);
        float sw = w - sx - pad - Ui.dpi(30f);
        searchRect.set(sx, Ui.dp(12f), sx + sw, Ui.dp(48f));
        boolean focused = search.hasFocus() || !query.isEmpty();
        Ui.glass(c, searchRect, searchRect.height() * 0.5f, focused ? Ui.GOLD : Ui.TINT, focused ? 0.14f : 0.06f);
        Ui.stroke(c, searchRect, searchRect.height() * 0.5f, Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD,
                search.hasFocus() ? 0.60f : 0.26f);
        Ui.icon(c, Ui.I_SEARCH, searchRect.left + Ui.dp(16f), searchRect.centerY(), Ui.dp(12f), Ui.WARM, 0.75f);

        // 页签
        int nAll = allChannels.size();
        int nFav = favs.size();
        float tabY = Ui.dp(58f), tabH = Ui.dp(50f), tabGap = Ui.dp(8f);
        float tabW = (w - pad * 2 - tabGap) * 0.5f;
        tabAll.set(pad, tabY, pad + tabW, tabY + tabH);
        tabFav.set(pad + tabW + tabGap, tabY, pad + tabW * 2 + tabGap, tabY + tabH);
        drawTab(c, tabAll, "频道", nAll, Ui.I_LIST, tab == 0, false);
        drawTab(c, tabFav, "收藏", nFav, Ui.I_STAR_ON, tab == 1, true);

        // 分隔线
        float lineY = tabY + tabH + Ui.dp(10f);
        android.graphics.Paint lp = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        lp.setColor(Ui.argb(0xFFFFFF, 0.09f));
        lp.setStrokeWidth(Ui.dp(1f));
        c.drawLine(pad, lineY, w - pad, lineY, lp);

        // 空态提示
        if (rows.isEmpty()) {
            String t1, t2;
            if (tab == 1) {
                if (query.isEmpty()) {
                    t1 = "还没有收藏的频道";
                    t2 = "在「频道」页点右侧的星标就能收藏";
                } else {
                    t1 = "收藏里没有匹配的频道";
                    t2 = "换个关键字试试";
                }
            } else if (query.isEmpty()) {
                t1 = "频道列表还在加载";
                t2 = "稍等一下，网页报回清单就会出来";
            } else {
                t1 = "没有匹配的频道";
                t2 = "换个关键字试试";
            }
            Ui.textV(c, t1, w * 0.5f, Ui.dp(156f), Ui.dp(12f), Ui.WARM, 0.66f, false, true);
            Ui.textV(c, t2, w * 0.5f, Ui.dp(180f), Ui.dp(11f), Ui.GOLD, 0.45f, false, true);
        }
    }

    private void drawTab(Canvas c, RectF r, String name, int count, int icon, boolean on, boolean isFav) {
        float rad = Math.min(Ui.dp(14f), r.height() * 0.36f);
        Ui.glass(c, r, rad, on ? Ui.GOLD : Ui.TINT, on ? 0.20f : 0.06f);
        if (on) Ui.stroke(c, r, rad, Math.max(1f, Ui.dp(1f) * 0.5f), Ui.GOLD, 0.55f);
        float font = Ui.dp(13f);
        float ic = Ui.dp(16f);
        float gap = Ui.dp(6f);
        float tw = Ui.textWidth(name, font, on);
        float group = ic + gap + tw;
        // 图标 + 名称作为一组水平居中，垂直上放在上半区；计数放到下半区，两者都按视觉中心对齐
        float gx = r.centerX() - group * 0.5f;
        float rowY = r.centerY() - Ui.dp(9f);
        Ui.icon(c, icon, gx + ic * 0.5f, rowY, ic, isFav ? Ui.GOLD : Ui.WARM, on ? 1f : 0.85f);
        Ui.textV(c, name, gx + ic + gap, rowY, font, on ? Ui.GOLD : Ui.WARM, on ? 1f : 0.92f, on, false);
        String cnt = String.valueOf(count);
        Ui.textV(c, cnt, r.centerX(), r.centerY() + Ui.dp(13f), Ui.dp(11f),
                on ? Ui.GOLD : Ui.WARM, on ? 0.72f : 0.60f, false, true);
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (e.getActionMasked() == MotionEvent.ACTION_UP) {
            float x = e.getX(), y = e.getY();
            if (closeRect.contains(x, y)) {
                if (listener != null) listener.onCloseDrawer();
                return true;
            }
            if (tabAll.contains(x, y)) {
                setTab(0);
                return true;
            }
            if (tabFav.contains(x, y)) {
                setTab(1);
                return true;
            }
            if (searchRect.contains(x, y)) {
                search.requestFocus();
                android.view.inputmethod.InputMethodManager imm =
                        (android.view.inputmethod.InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
                if (imm != null) imm.showSoftInput(search, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);
                return true;
            }
        }
        return super.onTouchEvent(e);
    }

    /* ------------------------------- 列表 ------------------------------- */

    private class Adapter extends BaseAdapter {
        @Override
        public int getCount() {
            return rows.size();
        }

        @Override
        public Object getItem(int position) {
            return rows.get(position);
        }

        @Override
        public long getItemId(int position) {
            return position;
        }

        @Override
        public View getView(int position, View convert, ViewGroup parent) {
            RowView v = convert instanceof RowView ? (RowView) convert : new RowView(getContext());
            if (v.getLayoutParams() == null) {
                v.setLayoutParams(new android.widget.AbsListView.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, Ui.dpi(48f)));
            }
            v.bind(rows.get(position));
            return v;
        }
    }

    private class RowView extends View {
        private Row row;
        private final RectF badge = new RectF();
        private final RectF starRect = new RectF();

        RowView(Context c) {
            super(c);
            setFocusable(true);
            setFocusableInTouchMode(false);
        }

        void bind(Row r) {
            row = r;
            invalidate();
        }

        @Override
        protected void onDraw(Canvas c) {
            if (row == null) return;
            int w = getWidth(), h = getHeight();
            RectF r = new RectF(0, 0, w, h);
            float rad = Ui.dp(12f);
            boolean focused = isFocused();
            if (row.current || focused) {
                Ui.glass(c, r, rad, row.current ? Ui.GOLD : Ui.TINT, row.current ? 0.26f : 0.13f);
                Ui.stroke(c, new RectF(0.5f, 0.5f, w - 0.5f, h - 0.5f), rad, Math.max(1f, Ui.dp(1f) * 0.5f),
                        Ui.GOLD, row.current ? 0.55f : 0.30f);
            }
            if (focused) {
                Ui.stroke(c, new RectF(1f, 1f, w - 1f, h - 1f), rad, Math.max(1.5f, Ui.dp(1.6f)), Ui.GOLD, 0.9f);
            }

            float bd = Math.min(Ui.dp(34f), h * 0.70f);
            badge.set(Ui.dp(9f), (h - bd) * 0.5f, Ui.dp(9f) + bd, (h + bd) * 0.5f);
            Ui.glass(c, badge, Ui.dp(10f), Ui.badgeColor(row.label), 0.85f);
            String shortName = Ui.badgeText(row.label);
            float bf = shortName.length() > 1 ? Math.min(Ui.dp(11f), bd * 0.34f) : Math.min(Ui.dp(14f), bd * 0.42f);
            Ui.textV(c, shortName, badge.centerX(), badge.centerY(), bf, 0xFFFAF0, 0.96f, true, true);

            float font = Ui.dp(13f);
            float tx = badge.right + Ui.dp(12f);
            float maxW = w - Ui.dp(42f) - tx - Ui.dp(6f);
            String label = row.label;
            if (Ui.textWidth(label, font, row.current) > maxW && maxW > 0) {
                while (label.length() > 1 && Ui.textWidth(label + "…", font, row.current) > maxW) {
                    label = label.substring(0, label.length() - 1);
                }
                label = label + "…";
            }
            Ui.textV(c, label, tx, h * 0.5f, font, row.current ? Ui.GOLD : Ui.WARM,
                    row.current ? 1f : 0.92f, row.current, false);

            starRect.set(w - Ui.dp(42f), 0, w - Ui.dp(8f), h);
            Ui.icon(c, row.fav ? Ui.I_STAR_ON : Ui.I_STAR, starRect.centerX(), h * 0.5f, Ui.dp(15f),
                    row.fav ? Ui.GOLD : Ui.WARM, row.fav ? 1f : 0.55f);
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            if (e.getActionMasked() == MotionEvent.ACTION_UP) {
                if (starRect.contains(e.getX(), e.getY())) {
                    if (listener != null && row != null) listener.onToggleFav(row.label);
                    return true;
                }
                if (row != null && listener != null) listener.onPickChannel(row.siteIndex, row.label);
                return true;
            }
            return true;
        }
    }
}
