//! 网页侧：注入脚本、状态上报、以及各种页面操作的 JS 片段。

use crate::logln;
use wry::WebView;

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// 纯净模式样式：只留 `<video>` 自己，其余一切（顶部导航、右侧频道栏、站点自带的播放器控件条、
/// 底部广告/提示浮层）全部不可见；视频本体用 fixed + 100vw/100vh + object-fit:cover 钉死在视口上，
/// 这样不管站点怎么排版（左侧还有导航列、容器带内边距）画面都从左上角铺到右下角，不会有白边黑边。
/// 用 `visibility` 而不是 `display:none` 隐藏，是因为 visibility 能被后代覆盖回来，
/// 一条规则就能把「除了视频以外所有元素」都盖住，站点动态插进来的节点也自动生效。
pub const CLEAN_CSS: &str = r#"html,body{margin:0!important;padding:0!important;width:100%!important;height:100%!important;overflow:hidden!important;background:#000!important;visibility:visible!important}
body *{visibility:hidden!important;animation:none!important;transition:none!important}
.ystv-kiosk{visibility:visible!important;position:static!important;transform:none!important;-webkit-transform:none!important;filter:none!important;perspective:none!important;will-change:auto!important;contain:none!important;margin:0!important;padding:0!important;border:0!important}
video{visibility:visible!important;position:fixed!important;left:-2px!important;top:-2px!important;right:auto!important;bottom:auto!important;width:calc(100vw + 4px)!important;height:calc(100vh + 4px)!important;min-width:0!important;min-height:0!important;max-width:none!important;max-height:none!important;margin:0!important;padding:0!important;border:0!important;object-fit:cover!important;background:#000!important;z-index:2147483647!important;opacity:1!important;filter:none!important;transform:none!important}
video,.ystv-kiosk,[class*="video-con"]{cursor:default!important}
"#;

/// 视频的填充方式：两种模式统一 `cover`（等比放大、多出来的那一点裁掉）。
/// 窗口是 16:9 时严丝合缝，全屏（16:10 屏）就左右各裁一点，画面绝不变形 ——
/// 用 `fill`（拉伸铺满）才会变形，所以这里要一直盯住它别被站点改成 fill。
pub fn fs_js(on: bool) -> String {
    format!(
        "(function(){{try{{document.documentElement.classList.toggle('ystv-fs',{});document.documentElement.style.background='#000';var b=document.body;if(b)b.style.background='#000';if(window.__ystvFsFix)window.__ystvFsFix();}}catch(e){{}}}})()",
        if on { "true" } else { "false" }
    )
}

/// 注入到网页：隐藏滚动条、黑色背景、纯净模式、上报 video 状态（每次导航都会执行）
pub fn init_js() -> String {
    let css = serde_json::to_string(CLEAN_CSS).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"
(function(){{
  var CLEAN_CSS={css};
  try{{
    var st=document.createElement('style');
    st.textContent='::-webkit-scrollbar{{width:0px;height:0px}}html,body{{background:#000!important}}';
    document.documentElement.appendChild(st);
  }}catch(e){{}}
  function applyClean(){{
    try{{
      var on = localStorage.getItem('ystv_clean')!=='0';
      var st=document.getElementById('ystv-clean-style');
      if(!st){{
        st=document.createElement('style'); st.id='ystv-clean-style';
        (document.head||document.documentElement).appendChild(st);
      }}
      var want = on?CLEAN_CSS:'';
      if(st.textContent!==want) st.textContent=want;
    }}catch(e){{}}
  }}
  applyClean();
  setInterval(applyClean,1200);
  // 给 video 到 <html> 的每一层祖先打上 .ystv-kiosk：把它们身上的
  // transform / filter / contain 清掉，fixed 定位才真的相对视口（否则会被祖先当成包含块，画面就缩在一角）
  function markKiosk(){{
    try{{
      var v=document.querySelector('video');
      if(!v||!v.parentElement) return;
      var cur=[], n=v;
      for(var i=0;i<40&&n&&n!==document.documentElement;i++){{ cur.push(n); n=n.parentElement; }}
      var old=window.__ystvChain||[];
      old.forEach(function(e){{ if(cur.indexOf(e)<0) e.classList.remove('ystv-kiosk'); }});
      cur.forEach(function(e){{ e.classList.add('ystv-kiosk'); }});
      window.__ystvChain=cur;
      // 站点会用内联样式（video.js 之类）指定 video 尺寸，而内联样式比样式表里的 !important 更优先，
      // 所以这里也用内联 !important 直接压一遍，保证 video 真的铺满视口。
      // 特别注意：比视口多出 2 逻辑像素（四边各探出 2px）—— 分数 DPI 缩放下 100vh 会四舍五入，
      // 差一点点就会在最上/最下留一条 1~2 物理像素的黑线（用户看到的就是"顶边一条黑线"），
      // 多铺一圈之后这条缝被画面自己盖住了。
      var KV=['position:fixed','left:-2px','top:-2px','right:auto','bottom:auto',
              'width:calc(100vw + 4px)','height:calc(100vh + 4px)','min-width:0px','min-height:0px',
              'max-width:none','max-height:none','margin:0px','padding:0px','border:0px',
              'object-fit:cover','object-position:center','transform:none','opacity:1',
              'visibility:visible','z-index:2147483647'];
      KV.forEach(function(p){{ var i=p.indexOf(':'); v.style.setProperty(p.slice(0,i),p.slice(i+1),'important'); }});
    }}catch(e){{}}
  }}
  markKiosk();
  setInterval(markKiosk,500);
  // 自检：加载完 8 秒报一次视口与 video 的实际绘制矩形，确认画面真的铺满（只报一次，不刷日志）
  setTimeout(function(){{
    try{{
      var v=document.querySelector('video');
      if(!v) return;
      var r=v.getBoundingClientRect();
      post({{t:'diag',vw:window.innerWidth,vh:window.innerHeight,
            cw:v.clientWidth,ch:v.clientHeight,
            rx:Math.round(r.left),ry:Math.round(r.top),
            rw:Math.round(r.width),rh:Math.round(r.height)}});
    }}catch(e){{}}
  }},8000);

  function post(o){{ try{{ window.ipc && window.ipc.postMessage(JSON.stringify(o)); }}catch(e){{}} }}
  // 把站点自己的频道清单报上来：站点的台名藏在深层节点里，直接按文本点很难命中，
  // 改成拿到清单后按索引点（顺序与站点一致）
  // 「（限免）/（VIP）」是站点贴在台名后面的标签，不进台名
  var TAGRE=/^[（(]?\s*(限免|VIP)\s*[)）]?$/i;
  function tagText(t){{ return TAGRE.test((t||'').replace(/\s+/g,'')); }}
  // 取元素里的文字，但把「（限免）/（VIP）」这类标签节点整块跳过
  function cleanText(e){{
    var out='';
    (function walk(n){{
      for(var i=0;i<n.childNodes.length;i++){{
        var c=n.childNodes[i];
        if(c.nodeType===3){{ out+=' '+c.nodeValue; }}
        else if(c.nodeType===1){{
          var ct=(c.textContent||'').replace(/\s+/g,'');
          if(ct && tagText(ct)) continue;
          walk(c);
        }}
      }}
    }})(e);
    return out.replace(/\s+/g,' ').trim();
  }}
  function chlist(){{
    try{{
      var cand=[].slice.call(document.querySelectorAll('[class*="tv-main-con-r-list"]'));
      var items=cand.filter(function(e){{
        var t=(e.textContent||'').replace(/\s+/g,' ').trim();
        return t && t.length<=18 && t.indexOf(' ')<0 && e.children.length<=2;
      }});
      var names=items.map(function(e){{
        // 命中的可能是「（限免）/(VIP)」那个标签 div，真正的行是它的父节点
        var isTag=(e.className||'').toString().indexOf('left-tag')>=0;
        var r=isTag? e.parentElement : e;
        var tagEl=r? r.querySelector('[class*="left-tag"]') : null;
        var tag=((tagEl&&tagEl.textContent)||'').trim();
        var n=cleanText(r||e);
        if(!n) n=cleanText(e);
        if(!n) n=(e.textContent||'').replace(/\s+/g,' ').trim();
        // VIP 台照样留在这个清单里（索引不能变），用前缀标出来，配置那侧按 VIP 排除
        return (/VIP/i.test(tag)? 'VIP ' : '') + n;
      }});
      if(names.length) post({{t:'chs',list:names}});
    }}catch(e){{}}
  }}
  chlist();
  setInterval(chlist,3000);
  function cur_ch(){{
    try{{
      var s=document.querySelector('.tvSelect');
      var t=s? (s.textContent||'').replace(/\\s+/g,' ').trim() : '';
      return t.length>24 ? t.slice(0,24) : t;
    }}catch(e){{ return ''; }}
  }}
  function cur_q(){{
    try{{
      var v=document.querySelector('video');
      var h=(v&&v.videoHeight)||0;
      if(!h) return '';
      if(h>=1000) return '蓝光';
      if(h>=700) return '超清';
      if(h>=500) return '高清';
      return '标清';
    }}catch(e){{ return ''; }}
  }}
  // 视频一律「等比铺满、多一点就裁掉」（cover）：窗口 16:9 时严丝合缝，
  // 全屏（16:10 屏）就左右各裁一点，画面不变形、也不留黑边。
  // 站点自己会往 video 上写内联 object-fit，内联样式压过样式表，
  // 靠 600ms 轮询补一次会跟站点来回拉锯（画面一下黑边一下铺满）。
  // 改成监听 video 的 style 属性，站点一改就立刻改回来 —— MutationObserver 的回调
  // 在下一帧绘制之前就跑完，所以站点那版根本不会被画出来。
  function fsFix(v){{
    if(!v) return;
    try{{
      if(v.style.getPropertyValue('object-fit')!=='cover'){{
        v.style.setProperty('object-fit','cover','important');
      }}
      if(v.style.getPropertyValue('object-position')!=='center'){{
        v.style.setProperty('object-position','center','important');
      }}
    }}catch(e){{}}
  }}
  window.__ystvFsFix=function(){{ fsFix(document.querySelector('video')); }};
  function fsWatch(v){{
    if(!v) return;
    if(!v.__ystvMO){{
      try{{
        v.__ystvMO=new MutationObserver(function(){{ fsFix(v); }});
        v.__ystvMO.observe(v,{{attributes:true,attributeFilter:['style','class']}});
      }}catch(e){{}}
    }}
    fsFix(v);
  }}
  function rep(){{
    var v=document.querySelector('video');
    if(!v) return;
    var dbg='';
    try{{
      var cs=getComputedStyle(v);
      var rr=v.getBoundingClientRect();
      dbg='cOf='+cs.objectFit+' iOf='+(v.style.objectFit||'-')+' box='+Math.round(rr.left)+','+Math.round(rr.top)+' '+Math.round(rr.width)+'x'+Math.round(rr.height)+' clip='+v.clientWidth+'x'+v.clientHeight+' ar='+(v.videoWidth||0)+'x'+(v.videoHeight||0)+' cls='+(document.documentElement.classList.contains('ystv-fs')?'1':'0');
    }}catch(e){{}}
    post({{t:'state',paused:!!v.paused,muted:!!(v.muted||v.volume===0),vol:v.volume||0,title:document.title||'',ch:cur_ch(),q:cur_q(),rs:v.readyState||0,ended:!!v.ended,pip:!!document.pictureInPictureElement,vidw:v.videoWidth||0,vidh:v.videoHeight||0,dbg:dbg}});
  }}
  setInterval(function(){{
    var v=document.querySelector('video');
    if(v && !v.__ystvHooked){{
      v.__ystvHooked=true;
      ['play','pause','volumechange','loadedmetadata','emptied'].forEach(function(e){{v.addEventListener(e,rep)}});
      // 换流时间线：换台后"黑一下"到底是哪一段，看这几行就清楚了
      ['emptied','loadstart','waiting','stalled','loadeddata','canplay','playing','seeking','seeked','resize'].forEach(function(e){{
        v.addEventListener(e,function(){{
          try{{ post({{t:'ev',m:e,rs:v.readyState||0,ms:Math.round(performance.now())}}); }}catch(x){{}}
        }});
      }});
    }}
    fsWatch(v);
    rep();
  }},600);
  document.addEventListener('keydown',function(e){{
    if(e.key===' '){{
      var v=document.querySelector('video');
      if(v){{ e.preventDefault(); v.paused? v.play(): v.pause(); }}
    }}
  }},true);

  // 双击画面 → 切全屏；单击画面 → 把收起的控制条叫回来
  // 只认真人点出来的事件：我们自己用 JS 点频道时会产生合成 click，
  // 那种不能当成「点画面」，否则一点台抽屉就被收起来了
  document.addEventListener('click',function(e){{
    if(e.isTrusted===false) return;
    post({{t:'click'}});
  }},true);
  document.addEventListener('dblclick',function(e){{
    if(e.isTrusted===false) return;
    e.preventDefault();
    post({{t:'dbl'}});
  }},true);
  // ← → 换频道
  document.addEventListener('keydown',function(e){{
    if(e.key==='ArrowLeft'){{ e.preventDefault(); post({{t:'nav',dir:-1}}); }}
    if(e.key==='ArrowRight'){{ e.preventDefault(); post({{t:'nav',dir:1}}); }}
  }},true);
  document.addEventListener('wheel',function(e){{
    var v=document.querySelector('video');
    if(!v) return;
    e.preventDefault();
    post({{t:'vol',dir:e.deltaY<0?1:-1}});
  }},{{passive:false,capture:true}});
}})();
"#,
        css = css
    )
}

/// 开关纯净模式（记到 localStorage，重载后依然生效）
pub fn clean_css_js(on: bool) -> String {
    let css = if on { CLEAN_CSS } else { "" };
    format!(
        r#"(function(){{
  try{{ localStorage.setItem('ystv_clean', '{flagv}'); }}catch(e){{}}
  var st=document.getElementById('ystv-clean-style');
  if(st) st.textContent={css};
  if(!{flagb}){{
    try{{
      [].slice.call(document.querySelectorAll('.ystv-kiosk')).forEach(function(e){{ e.classList.remove('ystv-kiosk'); }});
      window.__ystvChain=null;
    }}catch(e){{}}
  }}
}})()"#,
        flagv = if on { "1" } else { "0" },
        flagb = if on { "true" } else { "false" },
        css = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".into())
    )
}

pub const PLAY_PAUSE: &str = "(function(){try{var v=document.querySelector('video');if(!v)return'novideo';if(v.paused){v.play();return'play'}else{v.pause();return'pause'}}catch(e){return'err'}})()";

/// 读当前清晰度档位：站点的档位项是「蓝光 1080P / 超清 720P / 高清 540P」这种文本，
/// 选中态没有 class，所以直接按 video.videoHeight 反推最接近的一档。
#[allow(dead_code)]
pub const QUALITY_READ: &str = r#"(function(){
  try{
    var v=document.querySelector('video');
    var h=(v&&v.videoHeight)||0;
    if(!h) return '';
    if(h>=1000) return '蓝光';
    if(h>=700) return '超清';
    if(h>=500) return '高清';
    return '标清';
  }catch(e){ return ''; }
})()"#;

/// 点一下站点自己的清晰度档位：从当前分辨率找出现在是哪一档，再点下一档（循环）。
/// 站点的档位项（「蓝光 1080P / 超清 720P / 高清 540P」）平时是收在菜单里的、
/// 尺寸为 0，所以不做可见性过滤；如果整组都不可见，就先点当前档把菜单点开，
/// 隔一会儿再点目标档（菜单是异步渲染的）。
pub const QUALITY_NEXT: &str = r#"(function(){
  try{
    var v=document.querySelector('video');
    if(!v) return 'novideo';
    var re=/^(蓝光|超清|高清|标清|流畅|4K)\s*(1080P|720P|540P|480P|360P)?$/;
    function vis(e){ var r=e.getBoundingClientRect(); return r.width>0 && r.height>0; }
    function txt(e){ return (e.textContent||'').replace(/\s+/g,' ').trim(); }
    var all=[].slice.call(document.querySelectorAll('div,span,li,a,p')).filter(function(e){
      if(e.children.length>2) return false;
      var t=txt(e);
      return t && t.length<=10 && re.test(t);
    });
    var groups={};
    all.forEach(function(e){
      var t=txt(e);
      if(!groups[t]) groups[t]=[];
      groups[t].push(e);
    });
    var keys=Object.keys(groups);
    // 同一档在页面上有两种写法（按钮上的「蓝光」和菜单里的「蓝光 1080P」），
    // 只留带分辨率的那些，档位表才干净
    var withNum=keys.filter(function(k){ return /\d/.test(k); });
    if(withNum.length>=2) keys=withNum;
    if(keys.length<2) return 'noctl';
    var h=v.videoHeight||0;
    var cur = h>=1000?0 : h>=700?1 : h>=500?2 : 3;
    if(cur>=keys.length) cur=0;
    var nextKey=keys[(cur+1)%keys.length];
    function pick(k){
      var arr=groups[k];
      var vv=arr.filter(vis);
      var pool=vv.length?vv:arr;
      var wn=pool.filter(function(e){ return /\d/.test(txt(e)); });
      return wn.length?wn[0]:pool[0];
    }
    var target=pick(nextKey);
    var anyVis=false;
    for(var i=0;i<all.length;i++){ if(vis(all[i])){ anyVis=true; break; } }
    if(!anyVis){
      // 菜单收着：先点当前档把菜单展开，稍后点目标档
      pick(keys[cur]).click();
      setTimeout(function(){ try{ target.click(); }catch(e){} }, 420);
      return 'opening:'+nextKey;
    }
    target.click();
    return 'ok:'+nextKey;
  }catch(e){ return 'err:'+e.message; }
})()"#;

/// 点站点的指定档位（换台之后把用户上次选的清晰度补回去）。
/// 档位已一致就不动，省掉一次没有意义的换流。
pub fn quality_set_js(level: &str) -> String {
    let lvl = serde_json::to_string(level).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(){{
  try{{
    var target={lvl};
    if(!target) return 'none';
    var v=document.querySelector('video');
    if(!v) return 'novideo';
    var re=/^(蓝光|超清|高清|标清|流畅|4K)\s*(1080P|720P|540P|480P|360P)?$/;
    function vis(e){{ var r=e.getBoundingClientRect(); return r.width>0 && r.height>0; }}
    function txt(e){{ return (e.textContent||'').replace(/\s+/g,' ').trim(); }}
    function head(t){{ return t.split(/\s+/)[0]; }}
    var h=v.videoHeight||0;
    var curH = h>=1000?'蓝光' : h>=700?'超清' : h>=500?'高清' : '标清';
    if(curH===target) return 'same';
    var all=[].slice.call(document.querySelectorAll('div,span,li,a,p')).filter(function(e){{
      if(e.children.length>2) return false;
      var t=txt(e);
      return t && t.length<=10 && re.test(t);
    }});
    var pool=all.filter(function(e){{ return head(txt(e))===target; }});
    if(!pool.length) return 'noctl';
    var vv=pool.filter(vis);
    var wn=vv.filter(function(e){{ return /\d/.test(txt(e)); }});
    var el=wn.length?wn[0]:(vv.length?vv[0]:pool[0]);
    var anyVis=all.some(vis);
    if(!anyVis){{
      var curPool=all.filter(function(e){{ return head(txt(e))===curH; }});
      var cv=curPool.filter(vis);
      (cv.length?cv[0]:curPool[0]||el).click();
      setTimeout(function(){{ try{{ el.click(); }}catch(e){{}} }},420);
      return 'opening:'+target;
    }}
    el.click();
    return 'ok:'+target;
  }}catch(e){{ return 'err:'+e.message; }}
}})()"#,
        lvl = lvl
    )
}

/// 调试用：把页面里跟清晰度有关的 DOM 结构吐出来
#[allow(dead_code)]
pub const QUALITY_PROBE: &str = r#"(function(){
  var out=[];
  try{
    var v=document.querySelector('video');
    out.push('VH='+(v?v.videoHeight:0)+'x'+(v?v.videoWidth:0));
    var sel='[class*="qual"],[class*="defin"],[class*="clarity"],[class*="sharp"],[class*="rate"],[class*="level"]';
    [].slice.call(document.querySelectorAll(sel)).slice(0,15).forEach(function(e){
      var t=(e.textContent||'').replace(/\s+/g,' ').trim().slice(0,16);
      out.push(e.tagName+'.'+String(e.className).slice(0,36)+'='+t);
    });
    var c=document.querySelector('.tv-main-con-l-vid');
    if(c){
      var small=[].slice.call(c.querySelectorAll('*')).filter(function(e){
        var t=(e.textContent||'').trim();
        return e.children.length===0 && t.length>0 && t.length<=8;
      }).slice(0,25).map(function(e){return String(e.className).slice(0,20)+'='+(e.textContent||'').trim()});
      out.push('IN:'+small.join(' , '));
    }
  }catch(e){ out.push('ERR '+e.message); }
  return out.join(' || ');
})()"#;


pub const MUTE: &str = "(function(){try{var v=document.querySelector('video');if(!v)return'novideo';v.muted=!v.muted;if(!v.muted)v.volume=1;return v.muted?'mute':'unmute'}catch(e){return'err'}})()";

/// 卡住时跳到已缓冲末尾（直播追帧用得着）：比硬重载快得多，
/// 又能把"缓冲区里那点卡住的码流"丢掉，画面立刻继续走。
pub const SEEK_LIVE: &str = r#"(function(){
  try{
    var v=document.querySelector('video');
    if(!v) return 'novideo';
    var b=v.buffered;
    if(!b||!b.length) return 'nobuf';
    var end=b.end(b.length-1);
    if(!(end>0)) return 'nobuf';
    try{ v.currentTime=Math.max(0,end-0.25); }catch(e){ return 'seekerr'; }
    if(v.paused){ try{ v.play(); }catch(e){} }
    return 'ok:'+Math.round(end*10)/10;
  }catch(e){ return 'err'; }
})()"#;

pub const PIP: &str = "(function(){try{var v=document.querySelector('video');if(!v)return'novideo';if(document.pictureInPictureElement){document.exitPictureInPicture();return'exit'}v.requestPictureInPicture().catch(function(){});return'enter'}catch(e){return'err'}})()";

/// 按步数调音量（每步 5%）
pub fn volume_js(steps: i32) -> String {
    format!(
        r#"(function(){{
  try{{
    var v=document.querySelector('video');
    if(!v) return 'novideo';
    var cur = v.muted ? 0 : (v.volume||0);
    var nv = Math.max(0, Math.min(1, cur + {d} * 0.05));
    v.volume = nv;
    v.muted = nv < 0.005;
    return String(Math.round(nv*100));
  }}catch(e){{ return 'err' }}
}})()"#,
        d = steps
    )
}


/// 按站点频道清单里的索引点台（索引来自 init_js 上报的 list）
pub fn click_channel_js(i: usize) -> String {
    format!(
        r#"(function(){{
  try {{
    var cand=[].slice.call(document.querySelectorAll('[class*="tv-main-con-r-list"]'));
    var items=cand.filter(function(e){{
      var t=(e.textContent||'').replace(/\s+/g,' ').trim();
      return t && t.length<=18 && t.indexOf(' ')<0 && e.children.length<=2;
    }});
    var n=items[{i}];
    if(!n) return 'noidx';
    try{{ n.scrollIntoView({{block:'center'}}); }}catch(e){{}}
    n.click();
    return 'ok';
  }} catch(e) {{ return 'err:'+e.message }}
}})()"#,
        i = i
    )
}

pub fn eval(web: &WebView, js: &str) {
    if let Err(e) = web.evaluate_script(js) {
        logln(&format!("evaluate_script 失败: {e}"));
    }
}

pub fn eval_cb(web: &WebView, js: &str, cb: impl Fn(String) + Send + 'static) {
    if let Err(e) = web.evaluate_script_with_callback(js, cb) {
        logln(&format!("evaluate_script 失败: {e}"));
    }
}
