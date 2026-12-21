/* TV 注入脚本（与桌面版 web.rs 同一套逻辑，post 改为 Android 桥）
 * 只在文档里留 <video>，其余元素 visibility:hidden；video 用 cover 铺满视口。
 */
(function () {
  if (window.__tvInitDone) { return; }
  window.__tvInitDone = true;

  // 画面填充模式：cover = 等比裁剪铺满屏幕；contain = 完整画面（可能留黑边）
  window.__tvFitMode = 'contain';
  function fitMode() { return window.__tvFitMode === 'contain' ? 'contain' : 'cover'; }

  function cleanCss() {
    return 'html,body{margin:0!important;padding:0!important;width:100%!important;height:100%!important;overflow:hidden!important;background:#000!important;visibility:visible!important}\n' +
      'body *{visibility:hidden!important;animation:none!important;transition:none!important}\n' +
      '.ystv-kiosk{visibility:visible!important;position:static!important;transform:none!important;-webkit-transform:none!important;filter:none!important;perspective:none!important;will-change:auto!important;contain:none!important;margin:0!important;padding:0!important;border:0!important}\n' +
      'video{visibility:visible!important;position:fixed!important;left:-2px!important;top:-2px!important;right:auto!important;bottom:auto!important;width:calc(100vw + 4px)!important;height:calc(100vh + 4px)!important;min-width:0!important;min-height:0!important;max-width:none!important;max-height:none!important;margin:0!important;padding:0!important;border:0!important;object-fit:' + fitMode() + '!important;background:#000!important;background-image:none!important;z-index:2147483647!important;opacity:1!important;filter:brightness(var(--tvfb,1))!important;transform:none!important}\n' +
      'video::-webkit-media-controls-poster{display:none!important;background:none!important;opacity:0!important}\n' +
      'video{poster:none!important}\n' +
      'video,.ystv-kiosk,[class*="video-con"]{cursor:default!important}\n';
  }

  function post(o) { try { TvHost.post(JSON.stringify(o)); } catch (e) { } }

  /* 亮度：对 video 做 filter:brightness()，不加覆盖层（覆盖层会挡住网页触摸、还可能让视频层不合成） */
  window.__tvBrightPct = 100;
  function applyBright() {
    var p = window.__tvBrightPct;
    var f = (p >= 100) ? 'none' : 'brightness(' + (0.12 + 0.88 * p / 100).toFixed(3) + ')';
    var vs = document.querySelectorAll('video'), i;
    for (i = 0; i < vs.length; i++) {
      if (vs[i].__tvb !== f) {                     // 只在变化时写，避免每帧重排
        try { vs[i].__tvb = f; vs[i].style.setProperty('filter', f, 'important'); } catch (e) { }
      }
    }
    try {
      var s = document.documentElement.style;
      if (p >= 100) { s.removeProperty('--tvfb'); } else { s.setProperty('--tvfb', (0.12 + 0.88 * p / 100).toFixed(3)); }
    } catch (e) { }
  }
  window.__tvSetBright = function (pct) {
    window.__tvBrightPct = Math.max(0, Math.min(100, Math.round(pct || 0)));
    applyBright();
    return window.__tvBrightPct;
  };
  setInterval(applyBright, 500);   // 站点换 <video> 节点或重设样式时自动补回

  function applyClean() {
    try {
      var st = document.getElementById('ystv-clean-style');
      if (!st) {
        st = document.createElement('style');
        st.id = 'ystv-clean-style';
        (document.head || document.documentElement).appendChild(st);
      }
      if (st.textContent !== cleanCss()) { st.textContent = cleanCss(); }
    } catch (e) { }
  }
  applyClean();
  setInterval(applyClean, 1200);

  // 给 video 的祖先链打 .ystv-kiosk，清掉 transform/filter/contain，fixed 才真的相对视口
  function markKiosk() {
    try {
      var v = document.querySelector('video');
      if (!v || !v.parentElement) { return; }
      // 同一个 video 节点、祖先链没变就不用重复写 20 个 style（省主线程）
      if (window.__tvV === v && Date.now() - (window.__tvVt || 0) < 1500) { return; }
      window.__tvV = v;
      window.__tvVt = Date.now();
      var cur = [], n = v;
      for (var i = 0; i < 40 && n && n !== document.documentElement; i++) { cur.push(n); n = n.parentElement; }
      var old = window.__tvChain || [];
      old.forEach(function (e) { if (cur.indexOf(e) < 0) { e.classList.remove('ystv-kiosk'); } });
      cur.forEach(function (e) { e.classList.add('ystv-kiosk'); });
      window.__tvChain = cur;
      var KV = ['position:fixed', 'left:-2px', 'top:-2px', 'right:auto', 'bottom:auto',
        'width:calc(100vw + 4px)', 'height:calc(100vh + 4px)', 'min-width:0px', 'min-height:0px',
        'max-width:none', 'max-height:none', 'margin:0px', 'padding:0px', 'border:0px',
        'object-fit:' + fitMode(), 'object-position:center', 'transform:none', 'opacity:1',
        'visibility:visible', 'z-index:2147483647'];
      KV.forEach(function (p) { var i2 = p.indexOf(':'); v.style.setProperty(p.slice(0, i2), p.slice(i2 + 1), 'important'); });
      // 去掉站点海报（灰底大播放键占位），改用原生加载转圈
      if (v.hasAttribute('poster')) { v.removeAttribute('poster'); }
      v.style.setProperty('background-image', 'none', 'important');
    } catch (e) { }
  }
  markKiosk();
  setInterval(markKiosk, 500);

  // 站点台名藏在深层节点，直接按文本点难命中，改为按索引点
  /* ---------- 预热流媒体 CDN 连接：换台时省掉 DNS/TLS 握手 ---------- */
  var __tvWarmed = false;
  function warmHosts() {
    if (__tvWarmed) { return; }
    try {
      if (!window.performance || !performance.getEntriesByType) { return; }
      var ents = performance.getEntriesByType('resource') || [];
      if (ents.length < 8) { return; }
      var seen = {}, hosts = [];
      ents.forEach(function (e) {
        var m = /^https?:\/\/([^\/:]+)/i.exec(e.name || '');
        if (!m) { return; }
        var h = m[1].toLowerCase();
        if (seen[h]) { return; }
        if (/baidu|cnzz|doubleclick|google|umeng|tanx|miaozhen|admaster|gdt\.qq/.test(h)) { return; }
        if (h.indexOf('yangshipin') < 0 && !/m3u8|\.ts|flv|mp4|video|live|stream|cdn/i.test(e.name)) { return; }
        seen[h] = 1;
        hosts.push(h);
      });
      if (!hosts.length) { return; }
      hosts.slice(0, 6).forEach(function (h) {
        var l = document.createElement('link');
        l.rel = 'preconnect';
        l.href = 'https://' + h;
        l.setAttribute('crossorigin', 'anonymous');
        (document.head || document.documentElement).appendChild(l);
        var d = document.createElement('link');
        d.rel = 'dns-prefetch';
        d.href = 'https://' + h;
        (document.head || document.documentElement).appendChild(d);
      });
      __tvWarmed = true;
      post({ t: 'dbg', s: 'warm:' + hosts.length });
    } catch (e) { }
  }
  setInterval(warmHosts, 3000);

  var TAGRE = /^[（(]?\s*(限免|VIP)\s*[)）]?$/i;
  function tagText(t) { return TAGRE.test((t || '').replace(/\s+/g, '')); }
  function cleanText(e) {
    var out = '';
    (function walk(n) {
      for (var i = 0; i < n.childNodes.length; i++) {
        var c = n.childNodes[i];
        if (c.nodeType === 3) { out += ' ' + c.nodeValue; }
        else if (c.nodeType === 1) {
          var ct = (c.textContent || '').replace(/\s+/g, '');
          if (ct && tagText(ct)) { continue; }
          walk(c);
        }
      }
    })(e);
    return out.replace(/\s+/g, ' ').trim();
  }
  function listItems() {
    var cand = [].slice.call(document.querySelectorAll('[class*="tv-main-con-r-list"]'));
    return cand.filter(function (e) {
      var t = (e.textContent || '').replace(/\s+/g, ' ').trim();
      return t && t.length <= 18 && t.indexOf(' ') < 0 && e.children.length <= 2;
    });
  }

  /* ---------- 开机续播：自动点回上次退出的那个台 ---------- */
  window.__tvResumeLabel = '';
  window.__tvResumeDone = false;
  var __tvResumeT0 = 0;
  window.__tvResume = function (label) {
    window.__tvResumeLabel = label || '';
    window.__tvResumeDone = false;
    __tvResumeT0 = Date.now();
    return window.__tvResumeLabel ? 'armed' : 'empty';
  };
  function ckAll(s) { return (s || '').replace(/\s+/g, '').toUpperCase(); }
  function ckLoose(s) {
    var h = (s || '').trim().split(' ')[0], o = '';
    for (var i = 0; i < h.length; i++) {
      var c = h.charAt(i);
      if ('-_·:：'.indexOf(c) < 0) { o += c; }
    }
    return o.toUpperCase();
  }
  function tryResume(names, items) {
    try {
      var lab = window.__tvResumeLabel;
      if (!lab || window.__tvResumeDone) { return; }
      if (Date.now() - __tvResumeT0 > 25000) { window.__tvResumeLabel = ''; return; }
      if (!names || !items || !names.length) { return; }
      var idx = -1, i;
      for (i = 0; i < names.length; i++) { if (ckAll(names[i]) === ckAll(lab)) { idx = i; break; } }
      if (idx < 0) { for (i = 0; i < names.length; i++) { if (ckLoose(names[i]) === ckLoose(lab)) { idx = i; break; } } }
      if (idx < 0) { return; }
      // 站点正在放的就是这个台：不再点一次，点了反而多一次重缓冲
      var cur = cur_ch();
      if (!cur && Date.now() - __tvResumeT0 < 3000) { return; }   // 当前台还没读出来，下一轮再判断
      if (cur && ckAll(cur) === ckAll(names[idx])) {
        window.__tvResumeDone = true;
        window.__tvResumeLabel = '';
        post({ t: 'dbg', s: 'resume-same:' + names[idx] });
        return;
      }
      window.__tvResumeDone = true;
      window.__tvResumeLabel = '';
      var n = items[idx];
      try { n.scrollIntoView({ block: 'center' }); } catch (e) { }
      window.__tvHold = Date.now() + 900;
      window.__tvUserPause = false;
      window.__tvNudgeN = 0;
      n.click();
      post({ t: 'dbg', s: 'resume-click:' + names[idx] });
      post({ t: 'resumed', ch: names[idx] });
    } catch (e) { }
  }

  function chlist() {
    try {
      // 页面还没加载完时列表根本不存在，白扫一遍只是白占主线程
      if (document.readyState !== 'complete') { return; }
      var items = listItems();
      // 站点清单照抄，只有「(VIP)」付费台整条剔除；剔除后索引要跟着一起映射，
      // 所以这里同时维护「台名」和「能点的那个节点」两份对齐的数组
      var names = [], kids = [];
      for (var k = 0; k < items.length; k++) {
        var e = items[k];
        var isTag = (e.className || '').toString().indexOf('left-tag') >= 0;
        var r = isTag ? e.parentElement : e;
        var tagEl = r ? r.querySelector('[class*="left-tag"]') : null;
        var tag = ((tagEl && tagEl.textContent) || '').trim();
        if (/VIP/i.test(tag)) { continue; }
        var n = cleanText(r || e);
        if (!n) { n = cleanText(e); }
        if (!n) { n = (e.textContent || '').replace(/\s+/g, ' ').trim(); }
        if (!n) { continue; }
        names.push(n);
        kids.push(e);
      }
      if (names.length) {
        window.__tvNames = names;
        window.__tvItems = kids;
        post({ t: 'chs', list: names });
        tryResume(names, kids);
      }
    } catch (e) { }
  }
  chlist();
  setInterval(chlist, 4000);

  function cur_ch() {
    try {
      var s = document.querySelector('.tvSelect');
      var t = s ? (s.textContent || '').replace(/\s+/g, ' ').trim() : '';
      return t.length > 24 ? t.slice(0, 24) : t;
    } catch (e) { return ''; }
  }
  // 当前实际清晰度的完整名称（按视频真实高度换算，如「超清 720P」）
  function qLabelFull() {
    try {
      var v = document.querySelector('video');
      var h = (v && v.videoHeight) || 0;
      if (!h) { return ''; }
      var head = h >= 1000 ? '蓝光' : h >= 700 ? '超清' : h >= 500 ? '高清' : '标清';
      var res = h >= 1000 ? '1080P' : h >= 700 ? '720P' : h >= 500 ? '540P' : h >= 400 ? '480P' : '360P';
      return head + ' ' + res;
    } catch (e) { return ''; }
  }

  // 盯住切换结果：等画面真的以目标清晰度播起来，再回报（带完整名称）
  function watchQuality(target, type) {
    var t0 = Date.now();
    var retried = false;
    var iv = setInterval(function () {
      var v = document.querySelector('video');
      var lab = qLabelFull();
      var ok = !!(v && lab && lab.indexOf(target) === 0 && !v.paused
        && v.readyState >= 2 && (v.currentTime || 0) > 0.01);
      if (ok || Date.now() - t0 > 15000) {
        // 第一次没切成（菜单还没渲染出来之类），悄悄补点一次再判，别急着报失败
        if (!ok && !retried && (type || 'qe') === 'qe' && target) {
          retried = true;
          t0 = Date.now();
          try { window.__tv.qualitySet(target); } catch (e) { }
          return;
        }
        clearInterval(iv);
        post({ t: type || 'qe', q: ok ? lab : '', head: target, ok: ok });
      }
    }, 200);
  }

  function cur_q() {
    try {
      var v = document.querySelector('video');
      var h = (v && v.videoHeight) || 0;
      if (!h) { return ''; }
      if (h >= 1000) { return '蓝光'; }
      if (h >= 700) { return '超清'; }
      if (h >= 500) { return '高清'; }
      return '标清';
    } catch (e) { return ''; }
  }

  function fsFix(v) {
    if (!v) { return; }
    try {
      var m = fitMode();
      if (v.style.getPropertyValue('object-fit') !== m) { v.style.setProperty('object-fit', m, 'important'); }
      if (v.style.getPropertyValue('object-position') !== 'center') { v.style.setProperty('object-position', 'center', 'important'); }
    } catch (e) { }
  }
  window.__tvFsFix = function () { fsFix(document.querySelector('video')); };

  // ★ 铺满屏幕 / 正常显示 切换（由控制条「全屏」按钮调用）
  window.__tvSetFit = function (m) {
    window.__tvFitMode = (m === 'contain') ? 'contain' : 'cover';
    applyClean();
    markKiosk();
    fsFix(document.querySelector('video'));
    return window.__tvFitMode;
  };
  function fsWatch(v) {
    if (!v) { return; }
    if (!v.__tvMO) {
      try {
        v.__tvMO = new MutationObserver(function () { fsFix(v); });
        v.__tvMO.observe(v, { attributes: true, attributeFilter: ['style', 'class'] });
      } catch (e) { }
    }
    fsFix(v);
  }
  function rep() {
    var v = document.querySelector('video');
    if (!v) { return; }
    post({ t: 'state', paused: !!v.paused, muted: !!(v.muted || v.volume === 0), vol: v.volume || 0,
      title: document.title || '', ch: cur_ch(), q: cur_q(), rs: v.readyState || 0,
      pip: !!document.pictureInPictureElement });
  }
  setInterval(function () {
    var v = document.querySelector('video');
    if (v && !v.__tvHooked) {
      v.__tvHooked = true;
      ['play', 'pause', 'volumechange', 'loadedmetadata', 'emptied'].forEach(function (e) { v.addEventListener(e, rep); });
    }
    fsWatch(v);
    rep();
  }, 600);

  // 单击画面 → 叫回控制条；双击 → 全屏
  document.addEventListener('click', function (e) {
    if (e.isTrusted === false) { return; }
    post({ t: 'click' });
  }, true);
  document.addEventListener('dblclick', function (e) {
    if (e.isTrusted === false) { return; }
    e.preventDefault();
    post({ t: 'dbl' });
  }, true);
  document.addEventListener('keydown', function (e) {
    if (e.key === ' ') {
      var v = document.querySelector('video');
      if (v) { e.preventDefault(); v.paused ? v.play() : v.pause(); }
    }
  }, true);

  /* ---------- 供原生侧调用的动作 ---------- */
  window.__tv = {
    setFit: function (m) { return window.__tvSetFit(m); },
    playPause: function () {
      try {
        var v = document.querySelector('video');
        if (!v) { return 'novideo'; }
        window.__tvUserPause = !v.paused ? true : false;
        if (v.paused) { v.play(); return 'play'; }
        v.pause(); return 'pause';
      } catch (e) { return 'err'; }
    },
    mute: function () {
      try {
        var v = document.querySelector('video');
        if (!v) { return 'novideo'; }
        v.muted = !v.muted;
        if (!v.muted) { v.volume = 1; }
        return v.muted ? 'mute' : 'unmute';
      } catch (e) { return 'err'; }
    },
    volume: function (steps) {
      try {
        var v = document.querySelector('video');
        if (!v) { return -1; }
        var cur = v.muted ? 0 : (v.volume || 0);
        var nv = Math.max(0, Math.min(1, cur + steps * 0.05));
        v.volume = nv;
        v.muted = nv < 0.005;
        return Math.round(nv * 100);
      } catch (e) { return -1; }
    },
    /** 手势用：直接给音量百分比（0~100） */
    setVolume: function (pct) {
      try {
        var v = document.querySelector('video');
        if (!v) { return -1; }
        var nv = Math.max(0, Math.min(100, pct)) / 100;
        v.volume = nv;
        v.muted = nv < 0.005;
        return Math.round(nv * 100);
      } catch (e) { return -1; }
    },
    /** 当前音量百分比（音量键改过也是准的） */
    volumePct: function () {
      try {
        var v = document.querySelector('video');
        if (!v) { return 100; }
        return Math.round((v.muted ? 0 : (v.volume || 0)) * 100);
      } catch (e) { return 100; }
    },
    qualityNext: function () {
      try {
        var v = document.querySelector('video');
        if (!v) { return 'novideo'; }
        var re = /^(蓝光|超清|高清|标清|流畅|4K)\s*(1080P|720P|540P|480P|360P)?$/;
        function vis(e) { var r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; }
        function txt(e) { return (e.textContent || '').replace(/\s+/g, ' ').trim(); }
        var all = [].slice.call(document.querySelectorAll('div,span,li,a,p')).filter(function (e) {
          if (e.children.length > 2) { return false; }
          var t = txt(e);
          return t && t.length <= 10 && re.test(t);
        });
        var groups = {};
        all.forEach(function (e) { var t = txt(e); if (!groups[t]) { groups[t] = []; } groups[t].push(e); });
        var keys = Object.keys(groups);
        var withNum = keys.filter(function (k) { return /\d/.test(k); });
        if (withNum.length >= 2) { keys = withNum; }
        if (keys.length < 2) { return 'noctl'; }
        var h = v.videoHeight || 0;
        var cur = h >= 1000 ? 0 : h >= 700 ? 1 : h >= 500 ? 2 : 3;
        if (cur >= keys.length) { cur = 0; }
        var nextKey = keys[(cur + 1) % keys.length];
        function pick(k) {
          var arr = groups[k];
          var vv = arr.filter(vis);
          var pool = vv.length ? vv : arr;
          var wn = pool.filter(function (e) { return /\d/.test(txt(e)); });
          return wn.length ? wn[0] : pool[0];
        }
        var target = pick(nextKey);
        post({ t: 'qb', q: nextKey });
        watchQuality(nextKey, 'qe');
        var anyVis = all.some(vis);
        if (!anyVis) {
          pick(keys[cur]).click();
          setTimeout(function () { try { target.click(); } catch (e) { } }, 420);
          return 'opening:' + nextKey;
        }
        target.click();
        return 'ok:' + nextKey;
      } catch (e) { return 'err'; }
    },
    qualitySet: function (target) {
      try {
        if (!target) { return 'none'; }
        var v = document.querySelector('video');
        if (!v) { return 'novideo'; }
        var re = /^(蓝光|超清|高清|标清|流畅|4K)\s*(1080P|720P|540P|480P|360P)?$/;
        function vis(e) { var r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; }
        function txt(e) { return (e.textContent || '').replace(/\s+/g, ' ').trim(); }
        function head(t) { return t.split(/\s+/)[0]; }
        var h = v.videoHeight || 0;
        var curH = h >= 1000 ? '蓝光' : h >= 700 ? '超清' : h >= 500 ? '高清' : '标清';
        if (curH === target) { return 'same'; }
        var all = [].slice.call(document.querySelectorAll('div,span,li,a,p')).filter(function (e) {
          if (e.children.length > 2) { return false; }
          var t = txt(e);
          return t && t.length <= 10 && re.test(t);
        });
        var pool = all.filter(function (e) { return head(txt(e)) === target; });
        if (!pool.length) { return 'noctl'; }
        var vv = pool.filter(vis);
        var wn = vv.filter(function (e) { return /\d/.test(txt(e)); });
        var el = wn.length ? wn[0] : (vv.length ? vv[0] : pool[0]);
        var anyVis = all.some(vis);
        if (!anyVis) {
          var curPool = all.filter(function (e) { return head(txt(e)) === curH; });
          var cv = curPool.filter(vis);
          (cv.length ? cv[0] : curPool[0] || el).click();
          setTimeout(function () { try { el.click(); } catch (e) { } }, 420);
          return 'opening:' + target;
        }
        el.click();
        return 'ok:' + target;
      } catch (e) { return 'err'; }
    },
    clickChannel: function (i) {
      try {
        window.__tvHold = Date.now() + 700;
        window.__tvUserPause = false;
        window.__tvNudgeN = 0;
        var arr = window.__tvItems || listItems();
        var n = arr[i];
        if (!n) { return 'noidx'; }
        try { n.scrollIntoView({ block: 'center' }); } catch (e) { }
        n.click();
        post({ t: 'dbg', s: 'chclick:' + i });
        return 'ok';
      } catch (e) { return 'err'; }
    },
    // 换台后对齐清晰度：站点默认就是蓝光，偏好也是蓝光时什么都不做，省掉一次多余的重缓冲
    afterSwitch: function (pref) {
      var head = (pref || '').replace(/\s+/g, ' ').trim().split(' ')[0];
      if (!head || head === '蓝光' || head === '4K') { return 'default'; }
      var seq0 = window.__tvLoadSeq || 0;
      var t0 = Date.now(), pre = 0, applied = 0;
      var iv = setInterval(function () {
        var el = Date.now() - t0;
        if (el > 12000) { clearInterval(iv); return; }
        var v = document.querySelector('video');
        if (!v) { return; }
        var seq = window.__tvLoadSeq || 0;
        var newLoad = seq > seq0;
        var lab = qLabelFull();
        if (newLoad && lab && lab.indexOf(head) === 0 && !v.paused && v.readyState >= 2 && (v.currentTime || 0) > 0.01) {
          clearInterval(iv);
          post({ t: 'dbg', s: 'q-ok:' + lab });
          return;
        }
        if (!newLoad) {
          // 新流还没开始拉：先把档位压下去，命中就能省掉换台后那次重缓冲
          if (pre < 3 && !v.paused) {
            var pr = '';
            try { pr = window.__tv.qualitySet(head); } catch (e) { pr = 'err'; }
            pre++;
            if (pr.indexOf('opening') === 0 || pr.indexOf('ok') === 0) { pre = 99; }
            post({ t: 'dbg', s: 'q-pre:' + pr });
          }
          return;
        }
        // 新流已经起来但清晰度还是站点默认的：补点一次，允许重试一次
        if (applied >= 2) { return; }
        if (applied === 1 && el < 2500) { return; }
        applied++;
        var r = '';
        try { r = window.__tv.qualitySet(head); } catch (e) { r = 'err'; }
        post({ t: 'dbg', s: 'q-after' + applied + ':' + r });
      }, 250);
      return 'apply:' + head;
    }
  };

  /* ---------- 快速起播：先用低清晰度拉流出画面，播稳后再切回偏好清晰度 ---------- */
  window.__tvFast = null;
  window.__tvFastCancel = function () {
    if (window.__tvFast) {
      window.__tvFast.done = true;
      window.__tvFastPending = false;
      window.__tvFastOn = false;
    }
  };

  // 视频节点刚出现、还没 loadstart 之前，密集尝试把清晰度压到低档（这时改档不会多拉一次流）
  window.__tvFastDropQuality = function () {
    var st = window.__tvFast;
    if (!st || st.done || st.lowOk) { return; }
    var n = 0;
    var ivl = setInterval(function () {
      if (!st || st.done || st.lowOk) { clearInterval(ivl); return; }
      n++;
      if (n > 10) { clearInterval(ivl); return; }
      var r = '';
      try { r = window.__tv.qualitySet(st.low); } catch (e) { r = 'err'; }
      post({ t: 'dbg', s: 'drop' + n + ':' + r });
      if (r.indexOf('ok') === 0 || r.indexOf('same') === 0 || r.indexOf('opening') === 0) {
        st.lowOk = true;
        clearInterval(ivl);
      }
    }, 250);
  };

  window.__tvFastStart = function (low, target, stableMs) {
    if (!low || !target || low === target) { return 'skip'; }
    if (window.__tvFastOn) { return 'busy'; }
    window.__tvFastOn = true;
    var st = { low: low, target: target, stableMs: stableMs || 6000, done: false, lowOk: false,
      playMs: 0, lastCt: -1 };
    window.__tvFast = st;
    window.__tvFastPending = true;   // video 节点一出现就降档

    var iv = setInterval(function () {
      if (st.done) { clearInterval(iv); return; }
      var v = document.querySelector('video');
      if (!v) { return; }
      var playing = !v.paused && v.readyState >= 2 && v.videoWidth > 0 && (v.currentTime || 0) > 0;
      if (!playing) { st.playMs = 0; st.lastCt = -1; return; }
      if (st.lastCt >= 0 && Math.abs((v.currentTime || 0) - st.lastCt) < 0.2) {
        st.playMs = 0; st.lastCt = v.currentTime; return;   // 卡住了，重新计时
      }
      st.playMs += 500;
      st.lastCt = v.currentTime || 0;
      if (st.playMs >= st.stableMs) {
        st.done = true;
        clearInterval(iv);
        var r2 = '';
        try { r2 = window.__tv.qualitySet(st.target); } catch (e) { r2 = 'err'; }
        post({ t: 'dbg', s: 'fastrestore:' + r2 });
        watchQuality(st.target, 'q');
      }
    }, 500);
    return 'started';
  };

  /* ---------- 加载状态上报：没有出帧就算加载中，原生侧画转圈 ---------- */
  window.__tvHold = 0;
  var __tvLoading = null;
  var __tvT0 = Date.now();
  var __tvReloaded = false;
  var __tvNudgeT = 0, __tvNudgeN = 0;
  window.__tvUserPause = false;

  // 站点常把画面停在「点一下才播」的等待状态（就是那个灰底大三角），
  // 加载中每秒替用户点一次，省掉干等
  function nudge(v) {
    if (!v || window.__tvUserPause) { return; }
    if (Date.now() - __tvNudgeT < 350) { return; }   // 原来 1 秒一次，metadata 好了还要干等最多 1 秒才起播
    __tvNudgeT = Date.now();
    if (__tvNudgeN > 24) { return; }
    __tvNudgeN++;
    try {
      if (v.paused) { var pr = v.play(); if (pr && pr.catch) { pr.catch(function () { }); } }
      var btn = document.querySelector('[class*="play-btn"],[class*="playBtn"],[class*="big-play"],[class*="poster-play"]');
      if (btn) { btn.click(); }
    } catch (e) { }
  }

  function reportLoading() {
    try {
      if (window.__tvResumeLabel) { tryResume(window.__tvNames, window.__tvItems); }
      var on;
      var v = document.querySelector('video');
      if (v && window.__tvEvHook !== v) {
        window.__tvEvHook = v;
        ['loadstart', 'emptied', 'loadedmetadata', 'loadeddata', 'canplay', 'playing'].forEach(function (n) {
          v.addEventListener(n, function () {
            if (n === 'loadstart' || n === 'emptied') {
              window.__tvLoadStarted = true;
              window.__tvLoadSeq = (window.__tvLoadSeq || 0) + 1;
            }
            post({ t: 'dbg', s: 'ev:' + n + (n === 'playing' ? ' h=' + (v.videoHeight || 0) : '') });
          });
        });
        post({ t: 'dbg', s: 'video-found' });
        if (window.__tvFastPending) {
          window.__tvFastPending = false;
          window.__tvFastDropQuality();
        }
      }
      if (!v) { on = true; }
      else {
        var ready = v.readyState >= 2 && v.videoWidth > 0 && (v.currentTime || 0) > 0.01 && !v.ended;
        on = !ready;
        if (on) { nudge(v); } else { __tvNudgeN = 0; }
      }
      if (Date.now() < (window.__tvHold || 0)) { on = true; }
      if (on !== __tvLoading) {
        __tvLoading = on;
        post({ t: 'loading', on: on });
        post({ t: 'dbg', s: (on ? 'loading-on rs=' + (v ? v.readyState : -1) : 'loading-off') });
      }
      // 12 秒还没出 video 节点 = 页面卡住，自动重载一次（比干等像死机好）
      if (on && !__tvReloaded && !v && Date.now() - __tvT0 > 12000) {
        __tvReloaded = true;
        location.reload();
      }
    } catch (e) { }
  }
  /* ---------- 播放中断诊断 + 卡顿（缓存）判定 ---------- */
  window.__tvStallOn = false;
  var __tvSt = { ct: -1, moveAt: Date.now(), on: false, n: 0, winT0: Date.now(), warned: false, lastLog: 0 };
  // 记录站点自己的分片/清单请求，卡住时看是哪一条挂了
  window.__tvReq = [];
  function logReq(u, st, extra) {
    try {
      window.__tvReq.push({ u: String(u).slice(0, 120), s: st, t: Date.now() });
      if (window.__tvReq.length > 12) { window.__tvReq.shift(); }
      post({ t: 'dbg', s: 'req ' + st + ' ' + String(u).slice(0, 105) + (extra ? ' ' + extra : '') });
    } catch (e) { }
  }
  try {
    var __of = window.fetch;
    if (__of) {
      window.fetch = function (input) {
        var u = (typeof input === 'string') ? input : (input && input.url) || '';
        var p = __of.apply(this, arguments);
        if (p && p.then) {
          p.then(function (r) { if (!r.ok) { logReq(u, 'HTTP' + r.status); } return r; },
            function (e) { logReq(u, 'ERR', (e && e.name) || ''); });
        }
        return p;
      };
    }
  } catch (e) { }
  try {
    var __ox = XMLHttpRequest.prototype.open;
    var __os = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function (m, u) { this.__u = u; return __ox.apply(this, arguments); };
    XMLHttpRequest.prototype.send = function () {
      var x = this;
      x.addEventListener('error', function () { logReq(x.__u, 'XERR'); });
      x.addEventListener('timeout', function () { logReq(x.__u, 'XTIMEOUT'); });
      x.addEventListener('loadend', function () {
        if (x.status >= 400 || x.status === 0) { logReq(x.__u, 'X' + x.status); }
      });
      return __os.apply(this, arguments);
    };
  } catch (e) { }

  function bufferedEnd(v) {
    try {
      if (!v.buffered || !v.buffered.length) { return 0; }
      return v.buffered.end(v.buffered.length - 1);
    } catch (e) { return 0; }
  }
  function srcHost(v) {
    var s = (v && (v.currentSrc || v.src)) || '';
    var m = /^https?:\/\/([^\/:]+)/i.exec(s);
    return m ? m[1] : '';
  }
  function stallWatch() {
    var v = document.querySelector('video');
    if (!v) { return; }
    var now = Date.now();
    var ct = v.currentTime || 0;
    if (Math.abs(ct - __tvSt.ct) > 0.05) {
      __tvSt.ct = ct;
      __tvSt.moveAt = now;
      if (__tvSt.on) {
        __tvSt.on = false;
        __tvSt.reopened = false;
        __tvSt.seeked = false;
        __tvSt.hardReloaded = false;
        window.__tvStallOn = false;
        post({ t: 'stall', on: false, ct: Math.round(ct) });
        post({ t: 'dbg', s: 'stall-end ct=' + Math.round(ct) });
      } else if (now - (__tvSt.hb || 0) > 15000) {
        __tvSt.hb = now;
        post({ t: 'dbg', s: 'ok ct=' + ct.toFixed(1) + ' be=' + bufferedEnd(v).toFixed(1)
          + ' rs=' + v.readyState + ' nw=' + v.networkState + ' h=' + (v.videoHeight || 0) });
      }
      return;
    }
    if (v.paused || v.ended) {
      // 用户自己按暂停不算卡住：把卡住的提示收掉，也别再走救场阶梯（不然会把暂停顶掉）
      if (__tvSt.on) {
        __tvSt.on = false;
        __tvSt.reopened = false;
        __tvSt.seeked = false;
        __tvSt.hardReloaded = false;
        window.__tvStallOn = false;
        post({ t: 'stall', on: false, ct: Math.round(ct) });
        post({ t: 'dbg', s: 'stall-end paused ct=' + Math.round(ct) });
      }
      __tvSt.moveAt = now;      // 恢复播放后留 2.5 秒宽限，别立刻又判卡
      return;
    }
    if (now - __tvSt.moveAt < 2500) { return; }
    if (!__tvSt.on) {
      __tvSt.on = true;
      window.__tvStallOn = true;
      __tvSt.n++;
      if (now - __tvSt.winT0 > 90000) { __tvSt.winT0 = now; __tvSt.n = 1; __tvSt.warned = false; }
      post({ t: 'stall', on: true, ct: Math.round(ct), n: __tvSt.n });
      post({ t: 'dbg', s: 'stall n=' + __tvSt.n + ' rs=' + v.readyState + ' be=' + bufferedEnd(v).toFixed(1)
        + ' ct=' + ct.toFixed(1) + ' p=' + v.paused + ' e=' + v.ended + ' nw=' + v.networkState
        + ' h=' + (v.videoHeight || 0) + ' src=' + ((v.currentSrc || v.src || '').slice(0, 24)) });
      // 连续卡住：建议降清晰度（每轮只提一次）
      if (__tvSt.n >= 2 && !__tvSt.warned) {
        __tvSt.warned = true;
        post({ t: 'suggestLow', n: __tvSt.n, h: v.videoHeight || 0 });
      }
    } else if (now - __tvSt.lastLog > 3000) {
      __tvSt.lastLog = now;
      post({ t: 'dbg', s: 'stall-cont rs=' + v.readyState + ' be=' + bufferedEnd(v).toFixed(1)
        + ' ct=' + ct.toFixed(1) + ' ms=' + (now - __tvSt.moveAt) });
    }
    if (!__tvSt.on) { return; }
    // 卡住之后的自动救场阶梯：先催播，再重开当前台，最后硬刷页面
    var stuck = now - __tvSt.moveAt;
    if (stuck >= 6000 && !__tvSt.reopened) {
      __tvSt.reopened = true;
      try { var pr2 = v.play(); if (pr2 && pr2.catch) { pr2.catch(function () { }); } } catch (e) { }
      var idx = -1;
      var cur = cur_ch();
      if (cur && window.__tvNames) {
        for (var i = 0; i < window.__tvNames.length; i++) {
          if (ckAll(window.__tvNames[i]) === ckAll(cur)) { idx = i; break; }
        }
      }
      post({ t: 'dbg', s: 'stall-reopen idx=' + idx });
      if (idx >= 0) {
        try { window.__tv.clickChannel(idx); } catch (e) { }
      }
    } else if (stuck >= 12000 && !__tvSt.seeked) {
      // 重开没救回来：跳到缓冲末尾，逼播放器重新拉下一片
      __tvSt.seeked = true;
      var edge = bufferedEnd(v);
      post({ t: 'dbg', s: 'stall-seek edge=' + edge.toFixed(1) });
      try {
        if (edge > 0.5) { v.currentTime = Math.max(0, edge - 0.3); }
        var pr3 = v.play(); if (pr3 && pr3.catch) { pr3.catch(function () { }); }
      } catch (e) { }
    } else if (stuck >= 20000 && !__tvSt.hardReloaded) {
      __tvSt.hardReloaded = true;
      post({ t: 'hardReload', ch: cur_ch() });
    }
  }

  function hookStall(v) {
    if (!v || v.__tvStallHook) { return; }
    v.__tvStallHook = true;
    ['waiting', 'stalled', 'ended', 'error', 'pause', 'seeked', 'abort', 'suspend', 'ratechange'].forEach(function (n) {
      v.addEventListener(n, function () {
        var e = '';
        try { e = v.error ? (v.error.code + ':' + (v.error.message || '')) : ''; } catch (x) { }
        post({ t: 'dbg', s: 'ev:' + n + ' ct=' + (v.currentTime || 0).toFixed(1) + ' rs=' + v.readyState
          + ' be=' + bufferedEnd(v).toFixed(1) + ' p=' + v.paused + ' e=' + v.ended + ' nw=' + v.networkState
          + (e ? ' err=' + e : '') });
      });
    });
  }

  setInterval(function () {
    var v = document.querySelector('video');
    if (!v) { return; }
    hookStall(v);
    stallWatch();
  }, 500);

  reportLoading();
  setInterval(reportLoading, 180);

  /* ---------- 手势：左半边上下滑 = 屏幕亮度，右半边上下滑 = 音量 ---------- */
  window.__tvBrightPct = 100;      // Java 侧会把真实亮度同步过来
  var __g = { mode: 0, x: 0, y: 0, id: -1, base: 0, last: 0, moved: false, h: 1, t0: 0 };

  function gStart(e) {
    if (!e.touches || e.touches.length !== 1) { __g.mode = 0; return; }
    var t = e.touches[0];
    var w = window.innerWidth || document.documentElement.clientWidth || 1;
    var mode = 0;
    if (t.clientX < w * 0.40) { mode = 1; }        // 左：亮度
    else if (t.clientX > w * 0.60) { mode = 2; }   // 右：音量
    __g.mode = mode;
    __g.x = t.clientX;
    __g.y = t.clientY;
    __g.id = t.identifier;
    __g.moved = false;
    __g.t0 = Date.now();
    __g.h = window.innerHeight || document.documentElement.clientHeight || 1;
    __g.base = mode === 1 ? (window.__tvBrightPct || 0) : __tv.volumePct();
    __g.last = __g.base;
  }

  function gMove(e) {
    if (!__g.mode) { return; }
    var t = null, i;
    for (i = 0; i < e.touches.length; i++) {
      if (e.touches[i].identifier === __g.id) { t = e.touches[i]; break; }
    }
    if (!t) { return; }
    var dy = __g.y - t.clientY;                 // 往上滑变大
    if (!__g.moved) {
      if (Math.abs(dy) < 12) { return; }        // 小位移当点按，别误伤唤条/双击
      __g.moved = true;
    }
    try { e.preventDefault(); } catch (x) { }   // 手势已接管：别让页面滚动/拖进度
    var val = Math.round(__g.base + dy / (__g.h * 0.70) * 100);
    val = Math.max(0, Math.min(100, val));
    if (val === __g.last) { return; }
    __g.last = val;
    if (__g.mode === 1) {
      window.__tvBrightPct = val;
      post({ t: 'bright', v: val });
    } else {
      __tv.setVolume(val);
      post({ t: 'vol', v: val });
    }
  }

  function gEnd() {
    __g.mode = 0;
    __g.moved = false;
  }

  // 用捕获阶段挂在 window 上：站点自己的播放器 / 浮层会 stopPropagation，冒泡阶段收不到
  window.addEventListener('touchstart', gStart, { capture: true, passive: true });
  window.addEventListener('touchmove', gMove, { capture: true, passive: false });
  window.addEventListener('touchend', gEnd, { capture: true, passive: true });
  window.addEventListener('touchcancel', gEnd, { capture: true, passive: true });
})();
