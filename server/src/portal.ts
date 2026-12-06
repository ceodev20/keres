// Branded portal pages served directly by the Worker (no build step,
// no framework, no external assets  -  everything inline so the pages work
// from any browser with zero dependencies).
//
// Visual language mirrors the desktop app (Aurora: dusty-rose brand on a
// light canvas, dark-aware). Copy, element ids, and scripts are unchanged
// from the plain version  -  presentation only, so the desktop polling flow
// and the backend tests keep working untouched.

const CSS =
  `<style>` +
  `:root{color-scheme:light}` +
  `*{box-sizing:border-box}` +
  `body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:2rem 1rem;` +
  `font-family:"Inter",system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;` +
  `color:#17162b;background-color:#f6f6fb;` +
  `background-image:radial-gradient(700px 380px at 85% -5%,rgba(155,102,111,.14),transparent 60%),` +
  `radial-gradient(560px 380px at -5% 100%,rgba(155,102,111,.10),transparent 60%);` +
  `-webkit-font-smoothing:antialiased}` +
  `.card{width:100%;max-width:26rem;background:#fff;border:1px solid #e4e3f0;border-radius:20px;` +
  `padding:2rem;box-shadow:0 24px 64px -24px rgba(78,48,54,.25);text-align:center}` +
  `.badge{display:inline-flex;align-items:center;justify-content:center;width:44px;height:44px;` +
  `border-radius:14px;color:#fff;font-weight:800;font-size:20px;` +
  `background-image:linear-gradient(135deg,#9b666f 0%,#8a5560 55%,#74454e 100%);` +
  `box-shadow:0 8px 20px -8px rgba(116,69,78,.6);margin-bottom:1rem}` +
  `h1{font-size:1.25rem;line-height:1.4;margin:.25rem 0 .5rem;font-weight:650;letter-spacing:-.01em}` +
  `p{font-size:.925rem;line-height:1.6;color:#565472;margin:.5rem 0}` +
  `.muted{color:#8a88a6;font-size:.825rem}` +
  `.ok{color:#15803d}` +
  `.check{display:inline-flex;align-items:center;justify-content:center;width:28px;height:28px;` +
  `border-radius:999px;background:#f0fdf4;border:1px solid #bbf7d0;color:#15803d;` +
  `font-size:15px;font-weight:800;margin-bottom:.75rem}` +
  `.pill{display:inline-flex;align-items:center;gap:.5rem;margin-top:1rem;padding:.45rem .9rem;` +
  `border:1px solid #e4e3f0;border-radius:999px;background:#f1f0fa;color:#565472;font-size:.825rem}` +
  `.pill .dot{width:8px;height:8px;border-radius:999px;background:#9b666f;animation:pulse 1.6s ease-in-out infinite}` +
  `@keyframes pulse{0%,100%{opacity:1;transform:scale(1)}50%{opacity:.45;transform:scale(.8)}}` +
  `.err{background:#fef2f2;border:1px solid #fecaca;border-radius:12px;padding:.75rem 1rem}` +
  `.err h1{color:#991b1b}` +
  `footer{margin-top:1.5rem;font-size:.75rem;color:#8a88a6}` +
  `@media (prefers-color-scheme:dark){` +
  `body{color:#eeedf7;background-color:#0a0913;` +
  `background-image:radial-gradient(700px 380px at 85% -5%,rgba(155,102,111,.16),transparent 60%),` +
  `radial-gradient(560px 380px at -5% 100%,rgba(155,102,111,.08),transparent 60%)}` +
  `.card{background:#131120;border-color:#292540}` +
  `p{color:#a5a1c4}.muted{color:#6e6a92}` +
  `.pill{background:#1c1930;border-color:#292540;color:#a5a1c4}` +
  `.check{background:rgba(21,128,61,.15);border-color:rgba(21,128,61,.4)}` +
  `.err{background:rgba(153,27,27,.12);border-color:rgba(153,27,27,.4)}` +
  `.err h1{color:#fca5a5}footer{color:#6e6a92}}` +
  `@media (prefers-reduced-motion:reduce){.pill .dot{animation:none}}` +
  `</style>`;

function shell(title: string, body: string): string {
  return (
    `<!doctype html><html lang="en"><head><meta charset="utf-8">` +
    `<meta name="viewport" content="width=device-width,initial-scale=1">` +
    `<meta name="theme-color" content="#f6f6fb">` +
    `<title>${title}  -  Keres</title>${CSS}</head>` +
    `<body><main class="card"><div class="badge" aria-hidden="true">K</div>` +
    `${body}<footer>Keres  -  local-first browsing</footer></main></body></html>`
  );
}

/** Status page the desktop opens: "check your inbox", auto-continues. */
export function signInPage(linkId: string, pollPath: string): string {
  const safe = linkId.replace(/[^A-Za-z0-9_-]/g, "");
  return shell(
    "Sign in",
    `<h1>Check your inbox</h1>` +
      `<p>We emailed you a sign-in link. Open it on any device  -  this page continues by itself.</p>` +
      `<p class="muted">Nothing there? Look in spam or junk  -  new senders often land there first. Links expire after 10 minutes.</p>` +
      `<p class="pill"><span class="dot" aria-hidden="true"></span><span id="status">Waiting - </span></p>` +
      `<script>(function(){var n=0;var t=setInterval(async function(){` +
      `n++;if(n>150){clearInterval(t);document.getElementById('status').textContent='Still waiting  -  if you already signed in, you can close this tab and return to the app.';return;}` +
      `try{var r=await fetch('${pollPath}?link_id=${safe}');var b=await r.json();` +
      `if(b.status==='complete'){clearInterval(t);` +
      `document.getElementById('status').innerHTML='<span class=ok>You are signed in  -  return to the Keres app.</span>';}}catch(e){}` +
      `},2000);})();</script>`,
  );
}

/** Landing page after the email link is verified. */
export function signedInPage(ok: boolean, message: string) {
  const safe = message.replace(/[<>&"]/g, "");
  return shell(
    "Signed in",
    ok
      ? `<div class="check" aria-hidden="true"> - </div><h1 class="ok">You are signed in</h1><p>Return to the Keres app  -  it picks this up automatically.</p>`
      : `<div class="err"><h1>Sign-in didn't work</h1><p>${safe}</p></div><p class="muted">Start again from the Keres app to get a fresh link.</p>`,
  );
}

/** Landing page after a successful Lemon Squeezy purchase. */
export function billingSuccessPage(): string {
  return shell(
    "Welcome to Pro",
    `<div class="check" aria-hidden="true"> - </div><h1 class="ok">Welcome to Keres Pro</h1>` +
      `<p>Your payment went through. Return to the Keres app and press Refresh on your account  -  Pro unlocks within a minute.</p>`,
  );
}

/** Root landing page: reached when a sign-in redirect lands without a link
 *  context (e.g. a provider-level SITE_URL fallback). Never a dead end.
 *  Carries the same auto-complete script as the callback page: if the URL
 *  holds a session fragment it finishes the sign-in by verified email, so
 *  fallback clicks complete exactly like callback clicks. */
export function landingPage(): string {
  return shell(
    "Keres sign-in",
    `<h1>Keres sign-in</h1>` +
      `<p id="msg">If you just clicked a sign-in link, open the Keres app  -  it picks up your session automatically.</p>` +
      `<p class="muted">Link didn't work? Start again from the Keres app to get a fresh one. Links expire after 10 minutes.</p>` +
      `<script>(function(){var h=location.hash||"";` +
      `if(/otp_expired|access_denied/.test(h)&&!/[?&]?(access_token|token_hash|token)=/.test(location.search+" "+h)){` +
      `document.getElementById('msg').textContent='That sign-in link expired or was already used. Start again from the Keres app to get a fresh one.';return;}` +
      `var q=new URLSearchParams(location.search);` +
      `var f=new URLSearchParams(h.replace(/^#/,""));` +
      `var body={link_id:'',` +
      `access_token:f.get('access_token')||'',refresh_token:f.get('refresh_token')||'',` +
      `token_hash:q.get('token_hash')||'',token:q.get('token')||'',type:q.get('type')||f.get('type')||'magiclink'};` +
      `if(!body.access_token&&!body.token_hash&&!body.token)return;` +
      `document.getElementById('msg').textContent='Signing you in -  keep this tab open for a moment.';` +
      `fetch('/v1/auth/complete',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)})` +
      `.then(function(r){return r.json();})` +
      `.then(function(b){` +
      `if(b&&b.ok){document.getElementById('msg').textContent='You are signed in  -  return to the Keres app.';}` +
      `else{document.getElementById('msg').textContent=(b&&b.message)||'This sign-in link is invalid or expired. Start again from the Keres app.';}` +
      `})` +
      `.catch(function(){document.getElementById('msg').textContent='Could not reach the sign-in service. Check your connection, then reload this page.';});` +
      `})();</script>`,
  );
}

/**
 * Operator console (ADR-041). Served at GET /admin, same zero-dependency
 * Worker page pattern as the sign-in portal. The operator key lives in page
 * memory only (re-asked on reload, never stored). Narrow by design:
 * lookup, inspect, suspend/unsuspend, revoke a device, audit tail.
 */
export function adminPage(): string {
  return (
    `<!doctype html><html lang="en"><head><meta charset="utf-8">` +
    `<meta name="viewport" content="width=device-width,initial-scale=1">` +
    `<meta name="theme-color" content="#f6f6fb">` +
    `<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Cdefs%3E%3ClinearGradient id='g' x1='0' y1='0' x2='1' y2='1'%3E%3Cstop offset='0' stop-color='%239b666f'/%3E%3Cstop offset='.55' stop-color='%238a5560'/%3E%3Cstop offset='1' stop-color='%2374454e'/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width='64' height='64' rx='14' fill='url(%23g)'/%3E%3Ctext x='32' y='45' font-family='Arial,sans-serif' font-size='36' font-weight='bold' fill='white' text-anchor='middle'%3EK%3C/text%3E%3C/svg%3E">` +
    `<title>Operator console  -  Keres</title>${CSS}` +
    `<style>` +
    `.wide{max-width:68rem;text-align:left}` +
    `.admin-top{display:flex;align-items:center;justify-content:space-between;gap:1rem;padding-bottom:1rem;border-bottom:1px solid #e4e3f0;margin-bottom:1rem}` +
    `.admin-id{display:flex;align-items:center;gap:.75rem;min-width:0}` +
    `.admin-id h1{margin:0;font-size:1.15rem}` +
    `.admin-id p{margin:2px 0 0;font-size:.75rem;color:#8a88a6}` +
    `.stat-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(9rem,1fr));gap:.6rem;margin:.75rem 0 1rem}` +
    `.stat{background:#fbfaff;border:1px solid #e4e3f0;border-radius:14px;padding:.85rem .9rem;min-height:5.2rem}` +
    `.stat .k{font-size:.7rem;letter-spacing:.08em;text-transform:uppercase;color:#8a88a6;font-weight:700}` +
    `.stat .v{font-size:1.35rem;font-weight:700;letter-spacing:-.03em;margin-top:.35rem;color:#17162b}` +
    `.stat .s{font-size:.72rem;color:#8a88a6;margin-top:.2rem;line-height:1.35}` +
    `.stat.accent{background-image:linear-gradient(135deg,#9b666f 0%,#8a5560 55%,#74454e 100%);border:0;color:#fff}` +
    `.stat.accent .k,.stat.accent .s{color:rgba(255,255,255,.72)}.stat.accent .v{color:#fff}` +
    `.panel{background:#fbfaff;border:1px solid #e4e3f0;border-radius:16px;padding:1rem;margin:.6rem 0}` +
    `.panel-head{display:flex;align-items:center;justify-content:space-between;gap:.5rem;margin-bottom:.6rem}` +
    `.panel-head h2{margin:0;font-size:.8rem;text-transform:uppercase;letter-spacing:.08em;color:#8a88a6}` +
    `.tabs{display:flex;gap:.4rem;flex-wrap:wrap;margin:.4rem 0 .8rem}` +
    `.tabs button{padding:.45rem .8rem;border-radius:999px}` +
    `.tabs button.active{background:#17162b;color:#fff;border-color:#17162b}` +
    `#list table{font-size:.8rem}#list td{vertical-align:middle}` +
    `.meter{height:7px;border-radius:999px;background:#ece9f6;overflow:hidden;margin-top:.5rem}` +
    `.meter span{display:block;height:100%;border-radius:999px;background:linear-gradient(90deg,#9b666f,#74454e)}` +
    `.row{display:flex;gap:.5rem;flex-wrap:wrap;align-items:center;margin:.5rem 0}` +
    `input[type=text],input[type=password],textarea,select{flex:1;min-width:12rem;padding:.5rem .75rem;border:1px solid #e4e3f0;border-radius:10px;font:inherit;background:#fff;color:#17162b}` +
    `button{padding:.5rem 1rem;border:1px solid #e4e3f0;border-radius:10px;background:#f1f0fa;color:#17162b;font:inherit;cursor:pointer}` +
    `button.primary{background-image:linear-gradient(135deg,#9b666f 0%,#8a5560 55%,#74454e 100%);color:#fff;border:none}` +
    `button.danger{background:#fef2f2;border-color:#fecaca;color:#991b1b}` +
    `button:disabled{opacity:.5;cursor:default}` +
    `table{width:100%;border-collapse:collapse;font-size:.825rem;margin:.5rem 0}` +
    `th,td{text-align:left;padding:.4rem .5rem;border-bottom:1px solid #e4e3f0;vertical-align:top}` +
    `th{color:#8a88a6;font-weight:600}` +
    `code{font-size:.78rem;word-break:break-all}` +
    `.tag{display:inline-block;padding:.1rem .5rem;border-radius:999px;font-size:.75rem;border:1px solid #e4e3f0;background:#f1f0fa}` +
    `.tag.bad{background:#fef2f2;border-color:#fecaca;color:#991b1b}` +
    `.tag.warn{background:#fffbeb;border-color:#fde68a;color:#92400e}` +
    `.tag.good{background:#f0fdf4;border-color:#bbf7d0;color:#15803d}` +
    `#err{color:#991b1b;font-size:.875rem;min-height:1.25rem}[hidden]{display:none!important}` +
    `@media (max-width:640px){` +
    `.wide{padding:1.25rem;border-radius:16px}` +
    `h1{font-size:1.1rem}` +
    `.row{flex-direction:column;align-items:stretch}` +
    `input[type=text],input[type=password],textarea,select{min-width:0;width:100%}` +
    `button{min-height:44px;width:100%}` +
    `table{display:block;overflow-x:auto;-webkit-overflow-scrolling:touch}` +
    `th,td{white-space:nowrap}` +
    `th:first-child,td:first-child{white-space:normal}` +
    `.tabs button{width:auto}[hidden]{display:none!important}#list tr:first-child{display:none}` +
    `#overview .panel{overflow:visible}#overview table,#overview tbody,#overview tr,#overview td{display:block}#overview tr:first-child{display:none}` +
    `#overview tr{border:1px solid #e4e3f0;border-radius:12px;padding:.55rem .65rem;margin:.55rem 0}` +
    `#overview td{display:flex;justify-content:space-between;gap:1rem;border:0;padding:.18rem 0;white-space:normal}` +
    `#overview td:nth-child(2)::before{content:"Plan"}#overview td:nth-child(3)::before{content:"Compute"}#overview td:nth-child(4)::before{content:"Last active"}` +
    `#overview td:first-child{display:block}` +
    `#list table,#list tbody,#list tr,#list td{display:block}#list thead{display:none}` +
    `#list tr{border:1px solid #e4e3f0;border-radius:12px;padding:.55rem .65rem;margin:.55rem 0}` +
    `#list td{display:flex;justify-content:space-between;gap:1rem;border:0;padding:.18rem 0;white-space:normal}` +
    `#list td::before{content:"";color:#8a88a6;font-size:.72rem;font-weight:700;flex:0 0 auto}` +
    `#list td:nth-child(2)::before{content:"Name"}#list td:nth-child(3)::before{content:"Plan"}` +
    `#list td:nth-child(4)::before{content:"Devices"}#list td:nth-child(5)::before{content:"Cloud"}` +
    `#list td:nth-child(6)::before{content:"Cost"}#list td:nth-child(7)::before{content:"Last active"}` +
    `#list td:nth-child(8)::before{content:"Billing"}#list td:nth-child(9){justify-content:flex-end}` +
    `#list td:nth-child(1){display:block}#list td:nth-child(9) button{width:auto}` +
    `#list td:nth-child(1)::before{display:none}}` +
    `@media (prefers-color-scheme:dark){` +
    `input[type=text],input[type=password],textarea,select{background:#1c1930;border-color:#292540;color:#eeedf7}` +
    `button{background:#1c1930;border-color:#292540;color:#eeedf7}` +
    `button.danger{background:rgba(153,27,27,.15);border-color:rgba(153,27,27,.4);color:#fca5a5}` +
    `th,td{border-color:#292540}.tag{background:#1c1930;border-color:#292540}` +
    `.stat,.panel{background:#171425;border-color:#292540}.stat .v{color:#eeedf7}.stat .k,.stat .s{color:#8a86a8}` +
    `.tabs button.active{background:#eeedf7;color:#17162b;border-color:#eeedf7}.meter{background:#292540}` +
    `.admin-top{border-color:#292540}#list tr,#overview tr{border-color:#292540}}` +
    `</style></head>` +
    `<body><main class="card wide">` +
    `<div class="admin-top"><div class="admin-id">` +
    `<svg width="42" height="42" viewBox="0 0 64 64" role="img" aria-label="Keres"><defs><linearGradient id="kg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#9b666f"/><stop offset=".55" stop-color="#8a5560"/><stop offset="1" stop-color="#74454e"/></linearGradient></defs><rect width="64" height="64" rx="14" fill="url(#kg)"/><text x="32" y="45" font-family="Arial,sans-serif" font-size="36" font-weight="bold" fill="#fff" text-anchor="middle">K</text></svg>` +
    `<div><h1>Operator console</h1><p>Keres Cloud overview, accounts, devices, and announcements.</p></div>` +
    `</div><span class="tag good">Secure session</span></div>` +
    `<p class="muted">The key stays in this page's memory only. Every suspension, plan change, and revocation is audit-logged.</p>` +
    `<div class="row" id="unlockRow"><input id="key" type="password" placeholder="Operator key" autocomplete="off"><button class="primary" id="unlock">Unlock dashboard</button></div>` +
    `<div id="err" role="alert"></div>` +
    `<div id="app" hidden>` +
    `<div id="overview"></div>` +
    `<div class="tabs"><button id="tabA" class="active">Accounts</button><button id="tabI">Anonymous installs</button><button id="tabB">Broadcasts</button></div>` +
    `<div class="panel"><div class="panel-head"><h2 id="listTitle">Accounts</h2><span class="muted" id="listCount"></span></div>` +
    `<div class="row"><input id="q" type="text" placeholder="Search account id or name"><button id="search">Search</button></div>` +
    `<div id="list"></div></div>` +
    `<div class="panel"><div class="panel-head"><h2>Account detail</h2></div><div id="detail"><p class="muted">Pick an account above to inspect devices, plan, cloud usage, and audit history.</p></div></div>` +
    `</div><footer>Keres  -  operator console</footer></main>` +
    `<script>(function(){` +
    `var KEY="";` +
    `var err=function(t){document.getElementById('err').textContent=t||"";};` +
    `var api=function(path,opts){` +
    `opts=opts||{};opts.headers=Object.assign({"x-admin-key":KEY},opts.headers||{});` +
    `return fetch(path,opts).then(function(r){return r.json().then(function(b){return{status:r.status,body:b};});});` +
    `};` +
    `var esc=function(s){return String(s==null?"":s).replace(/[<>&"]/g,function(c){return{"<":"&lt;",">":"&gt;","&":"&amp;",'"':"&quot;"}[c];});};` +
    `var tag=function(t,cls){return '<span class="tag '+(cls||"")+'">'+esc(t)+"</span>";};` +
    `var when=function(ms){if(!ms)return " - ";try{return new Date(ms).toISOString().replace("T"," ").slice(0,16);}catch(e){return " - ";}};` +
    `var ago=function(ms){if(!ms)return "never";var s=Math.max(0,Math.floor((Date.now()-ms)/1000));` +
    `if(s<90)return "just now";var m=Math.floor(s/60);if(m<90)return m+"m ago";var h=Math.floor(m/60);if(h<48)return h+"h ago";return Math.floor(h/24)+"d ago";};` +
    `var statusTag=function(a){` +
    `if(a.suspended)return tag("suspended","bad");` +
    `return tag(a.plan==="pro"?"pro":"free",a.plan==="pro"?"good":"");};` +
    `var devTag=function(s){return s==="active"?tag("active","good"):s==="pending"?tag("pending","warn"):tag("revoked","bad");};` +
    `var setTab=function(id,title){["tabA","tabI","tabB"].forEach(function(x){document.getElementById(x).className=x===id?"active":"";});` +
    `document.getElementById("listTitle").textContent=title;};` +
    `var money=function(c){return "$"+(Math.max(0,c||0)/100).toFixed(2);};` +
    `var renderOverview=function(accounts){` +
    `var total=accounts.length,pro=0,suspended=0,devices=0,devicesActive=0,compute=0,limit=0,recurring=0,estimated=0,machines=0,schedules=0,anomalies=0;` +
    `accounts.forEach(function(a){if(a.plan==="pro")pro++;if(a.suspended)suspended++;devices+=a.deviceTotal||0;devicesActive+=a.deviceActive||0;compute+=a.computeMinutesUsed||0;limit+=a.computeMinutesLimit||0;recurring+=a.monthlyRecurringCents||0;estimated+=a.estimatedUsageCents||0;machines+=a.cloudMachineCount||0;schedules+=a.cloudScheduleCount||0;anomalies+=a.anomalyCount||0;});` +
    `var pct=limit>0?Math.min(100,Math.round(compute/limit*100)):0;` +
    `var top=accounts.slice().sort(function(a,b){return (b.computeMinutesUsed||0)-(a.computeMinutesUsed||0);}).slice(0,5);` +
    `document.getElementById("overview").innerHTML="<div class='stat-grid'>"+` +
    `"<div class='stat accent'><div class='k'>Accounts</div><div class='v'>"+total+"</div><div class='s'>"+pro+" Pro  -  "+suspended+" suspended</div></div>"+` +
    `"<div class='stat'><div class='k'>Active devices</div><div class='v'>"+devicesActive+"</div><div class='s'>of "+devices+" registered</div></div>"+` +
    `"<div class='stat'><div class='k'>Monthly recurring</div><div class='v'>"+money(recurring)+"</div><div class='s'>Estimated value "+money(estimated)+"</div></div>"+` +
    `"<div class='stat'><div class='k'>Cloud compute</div><div class='v'>"+compute+"m</div><div class='s'>of "+limit+"m allowed  -  "+pct+"%</div><div class='meter'><span style='width:"+pct+"%'></span></div></div>"+` +
    `"<div class='stat'><div class='k'>Cloud fleet</div><div class='v'>"+machines+"</div><div class='s'>"+schedules+" schedules</div></div>"+` +
    `"<div class='stat'><div class='k'>Anomalies</div><div class='v'>"+anomalies+"</div><div class='s'>"+(anomalies?"Needs review":"All clear")+"</div></div>"+` +
    `"</div><div class='panel'><div class='panel-head'><h2>Top cloud usage</h2><span class='muted'>This period</span></div>"+` +
    `"<table><tr><th>Account</th><th>Plan</th><th>Compute</th><th>Last active</th></tr>"+` +
    `top.map(function(a){return "<tr><td><strong>"+esc(a.displayLabel||a.id)+"</strong><br><span class='muted'><code>"+esc(a.id)+"</code></span></td><td>"+statusTag(a)+"</td><td>"+(a.computeMinutesUsed||0)+"m</td><td>"+ago(a.lastActiveMs)+"</td></tr>";}).join("")+` +
    `"</table></div>";};` +
    `var overviewLoaded=false;` +
    `var loadOverview=function(){if(overviewLoaded)return;api("/v1/admin/accounts?limit=200").then(function(r){if(r.status===200){overviewLoaded=true;renderOverview(r.body.accounts||[]);}});};` +
    `var VIEW="accounts";` +
    `var reload=function(){` +
    `if(VIEW==="installs"){loadInstallList(document.getElementById('q').value);}else if(VIEW==="broadcasts"){loadBroadcasts();}else{loadList(document.getElementById('q').value);}};` +
    `document.getElementById('tabA').onclick=function(){VIEW="accounts";setTab("tabA","Accounts");loadOverview();` +
    `document.getElementById('q').placeholder="Search account id or name";` +
    `document.getElementById('detail').innerHTML='<p class="muted">Pick an account above.</p>';reload();};` +
    `document.getElementById('tabI').onclick=function(){VIEW="installs";setTab("tabI","Anonymous installs");` +
    `document.getElementById('q').placeholder="Search install id or app version";` +
    `document.getElementById('detail').innerHTML='<p class="muted">Pick an install above. These machines never signed in  -  suspending one blocks its app with your message.';reload();};` +
    `document.getElementById('tabB').onclick=function(){VIEW="broadcasts";setTab("tabB","Broadcasts");` +
    `document.getElementById('q').placeholder="Broadcasts are newest-first";` +
    `document.getElementById('detail').innerHTML=` +
    `"<h1>Broadcast to every app</h1>"+` +
    `"<p class='muted'>Lands behind every user's bell icon within minutes. High priority also pops a modal they must close. Visible 1 - 90 days.</p>"+` +
    `'<div class="row"><input id="btitle" type="text" placeholder="Title (max 120 characters)"></div>'+` +
    `'<div class="row"><textarea id="bbody" rows="3" placeholder="Message (max 1000 characters)"></textarea></div>'+` +
    `'<div class="row"><select id="bpri"><option value="low">Low  -  bell only, no badge</option><option value="normal" selected>Normal  -  bell + unread badge</option><option value="high">High  -  bell + badge + popup modal</option></select>'+` +
    `'<span class="muted">Show to:</span> '+` +
    `'<label><input id="baud-anon" type="checkbox" checked> Anonymous</label>'+` +
    `'<label><input id="baud-free" type="checkbox" checked> Free</label>'+` +
    `'<label><input id="baud-pro" type="checkbox" checked> Pro</label>'+` +
    `'<span class="muted">(uncheck all = everyone)</span></div>'+` +
    `'<div class="row">'+` +
    `'<input id="blink" type="text" placeholder="Follow-up https link (optional)">'+` +
    `'<input id="bttl" type="text" placeholder="Days visible (default 30)">'+` +
    `'<input id="baccounts" type="text" placeholder="Target account id(s), comma-separated  -  blank = untargeted"></div>'+` +
    `'<div class="row"><button class="primary" id="bsend">Broadcast</button></div>';` +
    `document.getElementById('bsend').onclick=sendBroadcast;loadBroadcasts();};` +
    `function sendBroadcast(){` +
    `var ttl=parseInt(document.getElementById('bttl').value,10);` +
    `var audiences=[];` +
    `if(document.getElementById('baud-anon').checked)audiences.push("anonymous");` +
    `if(document.getElementById('baud-free').checked)audiences.push("free");` +
    `if(document.getElementById('baud-pro').checked)audiences.push("pro");` +
    `var payload={title:document.getElementById('btitle').value,body:document.getElementById('bbody').value,` +
    `priority:document.getElementById('bpri').value,audiences:audiences,link:document.getElementById('blink').value,` +
    `accountIds:document.getElementById('baccounts').value};` +
    `if(isFinite(ttl))payload.ttlDays=ttl;` +
    `api('/v1/admin/notifications',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(payload)}).then(function(r){` +
    `if(r.status===201){document.getElementById('btitle').value="";document.getElementById('bbody').value="";document.getElementById('blink').value="";document.getElementById('baccounts').value="";loadBroadcasts();}` +
    `else{err((r.body&&r.body.message)||"Broadcast failed.");}});}` +
    `function loadBroadcasts(){` +
    `api('/v1/admin/notifications').then(function(r){` +
    `if(r.status!==200){err((r.body&&r.body.message)||"Could not load broadcasts.");return;}` +
    `var rows=(r.body.notifications||[]).map(function(n){` +
    `var pri=n.priority==="high"?tag("high","bad"):n.priority==="low"?tag("low",""):tag("normal","warn");` +
    `var aud=(n.audiences&&n.audiences.length)?n.audiences.map(function(a){return tag(a,"");}).join(" "):tag("everyone","good");` +
    `var tgt=(n.accountIds&&n.accountIds.length)?n.accountIds.map(function(a){return tag(" -  "+a,"warn");}).join(" "):"";` +
    `return "<tr><td>"+when(n.createdAtMs)+"<br><span class='muted'>until "+when(n.expiresAtMs)+"</span></td><td>"+pri+"<br>"+aud+(tgt?"<br>"+tgt:"")+"</td>"+` +
    `"<td><strong>"+esc(n.title)+"</strong><br><span class='muted'>"+esc(n.body).slice(0,140)+(n.body&&n.body.length>140?" - ":"")+"</span>"+(n.link?'<br><code>'+esc(n.link)+"</code>":"")+"</td>"+` +
    `'<td><button class="danger" data-bdel="'+esc(n.id)+'">Delete</button></td></tr>';}).join("");` +
    `document.getElementById('list').innerHTML="<table><tr><th>Sent (until)</th><th>Priority</th><th>Message</th><th></th></tr>"+(rows||'<tr><td colspan="4">No broadcasts. Compose one below.</td></tr>')+"</table>";` +
    `var bd=document.getElementById('list').querySelectorAll('button[data-bdel]');` +
    `for(var b=0;b<bd.length;b++){bd[b].onclick=function(){` +
    `var id=this.getAttribute('data-bdel');` +
    `if(!confirm("Delete this broadcast from every app?"))return;` +
    `api('/v1/admin/notifications/'+encodeURIComponent(id),{method:'DELETE'}).then(function(x){` +
    `if(x.status===200){loadBroadcasts();}else{err("Delete failed.");}});};}` +
    `});};` +
    `document.getElementById('unlock').onclick=function(){` +
    `KEY=document.getElementById('key').value.trim();err("");` +
    `api('/v1/admin/accounts?limit=1').then(function(r){` +
    `if(r.status===200){document.getElementById('app').hidden=false;document.getElementById('unlockRow').hidden=true;loadOverview();loadList("");}` +
    `else if(r.status===503){err("The operator console is disabled on this backend (no key configured).");}` +
    `else{err("Wrong operator key.");KEY="";}` +
    `}).catch(function(){err("Could not reach the backend.");});};` +
    `document.getElementById('search').onclick=function(){reload();};` +
    `function loadList(q){` +
    `api('/v1/admin/accounts?search='+encodeURIComponent(q)+'&limit=200').then(function(r){` +
    `if(r.status!==200){err((r.body&&r.body.message)||"Lookup failed.");return;}` +
    `var rows=(r.body.accounts||[]).map(function(a){` +
    `var anom=(a.anomalyCount||0)>0?' <span class="tag bad"> -  '+a.anomalyCount+"</span>":"";` +
    `return "<tr><td><code>"+esc(a.id)+"</code><br><span class='muted'>since "+when(a.accountCreatedMs)+"</span></td><td>"+esc(a.displayLabel)+"</td><td>"+statusTag(a)+anom+"</td>"+` +
    `"<td>"+a.deviceActive+"/"+a.deviceTotal+(a.devicePending?" ("+a.devicePending+" waiting)":"")+"</td>"+` +
    `"<td>"+(a.cloudMachineCount?(a.computeMinutesUsed+"m / "+a.computeMinutesLimit+"m<br><span class='muted'>"+a.cloudMachineCount+" machine(s), "+a.cloudScheduleCount+" schedule(s)</span>"):"-")+"</td>"+` +
    `"<td>$"+((a.estimatedUsageCents||0)/100).toFixed(2)+"<br><span class='muted'>compute $"+((a.computeValueCents||0)/100).toFixed(2)+" + recurring</span></td>"+` +
    `"<td>"+ago(a.lastActiveMs)+"</td>"+` +
    `"<td>"+esc(a.subscriptionStatus)+"  -  $"+((a.monthlyRecurringCents||0)/100).toFixed(2)+"/mo"+'</td><td><button data-id="'+esc(a.id)+'">Open</button></td></tr>';}).join("");` +
    `document.getElementById('listCount').textContent=(r.body.accounts||[]).length+" shown";document.getElementById('list').innerHTML="<table><tr><th>Account (since)</th><th>Name</th><th>Plan</th><th>Devices</th><th>Cloud</th><th>Cost</th><th>Last active</th><th>Billing</th><th></th></tr>"+(rows||'<tr><td colspan="9">No accounts.</td></tr>')+"</table>";` +
    `var btns=document.getElementById('list').querySelectorAll('button[data-id]');` +
    `for(var i=0;i<btns.length;i++){btns[i].onclick=function(){loadDetail(this.getAttribute('data-id'));};}` +
    `});};` +
    `function loadInstallList(q){` +
    `api('/v1/admin/installs?search='+encodeURIComponent(q)+'&limit=50').then(function(r){` +
    `if(r.status!==200){err((r.body&&r.body.message)||"Lookup failed.");return;}` +
    `var rows=(r.body.installs||[]).map(function(x){` +
    `return "<tr><td><code>"+esc(x.installId)+"</code><br><span class='muted'>first "+when(x.firstSeenMs)+"</span></td>"+` +
    `"<td>"+esc(x.appVersion||" - ")+"</td><td>"+esc(x.platform||" - ")+(x.client?"  -  "+esc(x.client):"")+"</td>"+` +
    `"<td>"+(x.suspended?tag("suspended","bad"):tag("free",""))+(x.accountId?" "+tag("claimed","good"):"")+"</td>"+` +
    `"<td>"+ago(x.lastSeenMs)+"</td>"+` +
    `'</td><td><button data-install="'+esc(x.installId)+'">Open</button></td></tr>';}).join("");` +
    `document.getElementById('list').innerHTML="<table><tr><th>Install (first seen)</th><th>App</th><th>Platform</th><th>Standing</th><th>Last active</th><th></th></tr>"+(rows||'<tr><td colspan="6">No installs.</td></tr>')+"</table>";` +
    `var ib=document.getElementById('list').querySelectorAll('button[data-install]');` +
    `for(var k=0;k<ib.length;k++){ib[k].onclick=function(){openInstall(this.getAttribute('data-install'));};}` +
    `});};` +
    `function openInstall(id){` +
    `api('/v1/admin/installs/'+encodeURIComponent(id)).then(function(r){` +
    `if(r.status!==200){err((r.body&&r.body.message)||"Install not found.");return;}` +
    `var x=r.body.install;` +
    `document.getElementById('detail').innerHTML=` +
    `"<h1><code>"+esc(x.installId)+"</code></h1>"+` +
    `"<p>"+(x.suspended?tag("suspended","bad"):tag("free",""))+(x.accountId?" claimed by <code>"+esc(x.accountId)+"</code>":" never signed in")+"</p>"+` +
    `(x.suspended&&x.suspendedReason?"<p>Reason: "+esc(x.suspendedReason)+"</p>":"")+` +
    `(x.suspended&&x.suspendedMessage?"<p>"+esc(x.suspendedMessage)+"</p>":"")+` +
    `"<p class='muted'>App "+esc(x.appVersion||" - ")+"  -  "+esc(x.platform||" - ")+(x.client?"  -  "+esc(x.client):"")+"  -  first "+when(x.firstSeenMs)+"  -  last active "+ago(x.lastSeenMs)+(x.lastCountry?"  -  "+esc(x.lastCountry):"")+"</p>"+` +
    `'<div class="row"><input id="reason" type="text" placeholder="Suspension reason (required, for your records)">'+` +
    `'<input id="umsg" type="text" placeholder="Message the user sees in the app (optional)">'+` +
    `(x.suspended?'<button id="iunsuspend">Unsuspend</button>':'<button class="danger" id="isuspend">Suspend</button>')+` +
    `' <button class="danger" id="idelete">Delete install</button></div>';` +
    `var s=document.getElementById('isuspend');` +
    `if(s){s.onclick=function(){` +
    `var reason=document.getElementById('reason').value;` +
    `if(!reason.trim()){err("A reason is required to suspend.");return;}` +
    `var umsg=document.getElementById('umsg').value;` +
    `if(!confirm("Suspend install "+x.installId+"? Its app stops with your message."))return;` +
    `api('/v1/admin/installs/'+encodeURIComponent(x.installId)+'/suspend',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({reason:reason,message:umsg})}).then(function(z){` +
    `if(z.status===200){openInstall(x.installId);reload();}else{err((z.body&&z.body.message)||"Suspend failed.");}});};}` +
    `var u=document.getElementById('iunsuspend');` +
    `if(u){u.onclick=function(){` +
    `if(!confirm("Unsuspend install "+x.installId+"?"))return;` +
    `api('/v1/admin/installs/'+encodeURIComponent(x.installId)+'/unsuspend',{method:'POST'}).then(function(z){` +
    `if(z.status===200){openInstall(x.installId);reload();}else{err((z.body&&z.body.message)||"Unsuspend failed.");}});};}` +
    `var del=document.getElementById('idelete');` +
    `if(del){del.onclick=function(){` +
    `if(!confirm("DELETE install "+x.installId+" and its history? This cannot be undone."))return;` +
    `api('/v1/admin/installs/'+encodeURIComponent(x.installId),{method:'DELETE'}).then(function(z){` +
    `if(z.status===200){document.getElementById('detail').innerHTML='<p class="muted">Install deleted.</p>';reload();}else{err((z.body&&z.body.message)||"Delete failed.");}});};}` +
    `});};` +
    `function loadDetail(id){` +
    `api('/v1/admin/accounts/'+encodeURIComponent(id)).then(function(r){` +
    `if(r.status!==200){err((r.body&&r.body.message)||"Account not found.");return;}` +
    `var a=r.body.account;` +
    `var devs=(r.body.devices||[]).map(function(d){` +
    `return "<tr><td><code>"+esc(d.deviceId)+"</code><br><span class='muted'>first "+when(d.registeredAtMs)+"</span></td><td>"+esc(d.name)+"</td><td>"+esc(d.platform)+(d.client?"  -  "+esc(d.client):"")+(d.appVersion?"  -  v"+esc(d.appVersion):"")+"</td><td>"+devTag(d.status)+"</td>"+` +
    `"<td>"+esc(d.lastCountry||" - ")+"<br><span class='muted'>"+ago(d.lastSeenMs)+"</span></td><td>"+(d.signInCount||0)+"</td>"+` +
    `'<td>'+(d.status==="revoked"?"":'<button data-revoke="'+esc(d.deviceId)+'">Revoke</button>')+"</td></tr>";}).join("");` +
    `var audit=(r.body.audit||[]).map(function(e){` +
    `return "<tr data-ev=\\""+esc(e.event)+"\\"><td><code>"+esc(e.event)+"</code></td><td><code>"+esc(e.deviceId)+"</code></td><td>"+new Date(e.atMs).toISOString()+"</td></tr>";}).join("");` +
    `var anomalies=(r.body.anomalies||[]).map(function(x){` +
    `return tag((x.severity==="high"?" -  ":"")+x.message,x.severity==="high"?"bad":x.severity==="low"?"":"warn");}).join(" ");` +
    `var alerts=(r.body.alerts||[]).map(function(x){return tag(x,"warn");}).join(" ");` +
    `var planLine="Plan: "+statusTag({suspended:false,plan:a.plan});` +
    `planLine+="  -  "+esc(a.cloudPack)+" cloud  -  "+a.computeMinutesUsed+"m / "+a.computeMinutesLimit+"m used  -  "+a.cloudMachineCount+" machine(s)  -  Cloud Files "+Math.round((a.cloudFilesQuotaBytes||0)/1073741824)+" GB  -  $"+((a.monthlyRecurringCents||0)/100).toFixed(2)+"/mo";` +
    `if(a.plan==="pro"&&a.proExpiresAtMs){planLine+=" until "+when(a.proExpiresAtMs);}` +
    `else if(a.plan==="pro"){planLine+=" (no expiry  -  purchase or manual)";}` +
    `document.getElementById('detail').innerHTML=` +
    `"<h1>"+esc(a.displayLabel||a.id)+"</h1>"+` +
    `"<p><code>"+esc(a.id)+"</code> "+statusTag(a)+(a.suspended&&a.suspendedReason?"  -  "+esc(a.suspendedReason):"")+"</p>"+` +
    `(a.suspended&&a.suspendedMessage?"<p>"+esc(a.suspendedMessage)+"</p>":"")+` +
    `(anomalies?"<h1>Anomalies</h1><p>"+anomalies+"</p>":"")+` +
    `(alerts?"<p>"+alerts+"</p>":"")+` +
    `"<h1>"+planLine+"</h1>"+` +
    `'<div class="row"><select id="pplan"><option value="pro">Pro</option><option value="agency">Agency</option></select>'+` +
    `'<input id="pdays" type="text" placeholder="Days, e.g. 30 (blank = no expiry)">'+` +
    `'<button id="pgrant">Grant plan</button><button id="prevoke">Set Free</button></div>'+` +
    `'<div class="row"><button class="danger" id="adelete">Delete account</button></div>'+` +
    `'<div class="row"><input id="reason" type="text" placeholder="Suspension reason (required, for your records)">'+` +
    `'<input id="umsg" type="text" placeholder="Message the user sees in the app (optional)">'+` +
    `(a.suspended?'<button id="unsuspend">Unsuspend</button>':'<button class="danger" id="suspend">Suspend</button>')+"</div>"+` +
    `"<h1>Devices ("+(r.body.devices||[]).length+")</h1>"+` +
    `"<table><tr><th>Device (first seen)</th><th>Name</th><th>Platform</th><th>Status</th><th>Seen (last active)</th><th>Sign-ins</th><th></th></tr>"+(devs||"")+"</table>"+` +
    `"<h1>Audit <span class='muted'>(routine approvals hidden)</span> <button id='auditall'>Show all</button></h1>"+` +
    `"<table><tr><th>Event</th><th>Device</th><th>At</th></tr>"+(audit||"")+"</table>";` +
    `var ROUTINE=["device.auto_approved","device.auto_approved_purchase"];` +
    `var showAll=false;` +
    `var applyAuditFilter=function(){` +
    `var rows=document.getElementById('detail').querySelectorAll('tr[data-ev]');` +
    `for(var f=0;f<rows.length;f++){` +
    `var hide=!showAll&&ROUTINE.indexOf(rows[f].getAttribute('data-ev'))>=0;` +
    `rows[f].style.display=hide?"none":"";}` +
    `document.getElementById('auditall').textContent=showAll?"Hide routine":"Show all";};` +
    `applyAuditFilter();` +
    `document.getElementById('auditall').onclick=function(){showAll=!showAll;applyAuditFilter();};` +
    `var pg=document.getElementById('pgrant');` +
    `if(pg){pg.onclick=function(){` +
    `var raw=document.getElementById('pdays').value.trim();` +
    `var days=raw===""?0:parseInt(raw,10);` +
    `var plan=document.getElementById('pplan').value;` +
    `if(!isFinite(days)||days<0||days>3650){err("Days must be blank or 0 - 3650.");return;}` +
    `var label=days>0?days+" days":"no expiry";` +
    `if(!confirm("Grant "+plan+" to "+a.id+" for "+label+"?"))return;` +
    `api('/v1/admin/accounts/'+encodeURIComponent(a.id)+'/plan',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({plan:plan,days:days})}).then(function(x){` +
    `if(x.status===200){loadDetail(a.id);loadList(document.getElementById('q').value);}else{err((x.body&&x.body.message)||"Grant failed.");}});};}` +
    `var pr=document.getElementById('prevoke');` +
    `if(pr){pr.onclick=function(){` +
    `if(!confirm("Set "+a.id+" back to Free? Pro value stops immediately."))return;` +
    `api('/v1/admin/accounts/'+encodeURIComponent(a.id)+'/plan',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({plan:"free"})}).then(function(x){` +
    `if(x.status===200){loadDetail(a.id);loadList(document.getElementById('q').value);}else{err((x.body&&x.body.message)||"Revoke failed.");}});};}` +
    `var ad=document.getElementById('adelete');` +
    `if(ad){ad.onclick=function(){` +
    `if(!confirm("DELETE account "+a.id+" and ALL its devices, entitlements and history? This cannot be undone."))return;` +
    `api('/v1/admin/accounts/'+encodeURIComponent(a.id),{method:'DELETE'}).then(function(x){` +
    `if(x.status===200){document.getElementById('detail').innerHTML='<p class="muted">Account deleted.</p>';reload();}else{err((x.body&&x.body.message)||"Delete failed.");}});};}` +
    `var s=document.getElementById('suspend');` +
    `if(s){s.onclick=function(){` +
    `var reason=document.getElementById('reason').value;` +
    `if(!reason.trim()){err("A reason is required to suspend.");return;}` +
    `var umsg=document.getElementById('umsg').value;` +
    `if(!confirm("Suspend "+a.id+"? All Pro value stops immediately."))return;` +
    `api('/v1/admin/accounts/'+encodeURIComponent(a.id)+'/suspend',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({reason:reason,message:umsg})}).then(function(x){` +
    `if(x.status===200){loadDetail(a.id);loadList(document.getElementById('q').value);}else{err((x.body&&x.body.message)||"Suspend failed.");}});};}` +
    `var u=document.getElementById('unsuspend');` +
    `if(u){u.onclick=function(){` +
    `if(!confirm("Unsuspend "+a.id+"? Pro value resumes on approved devices."))return;` +
    `api('/v1/admin/accounts/'+encodeURIComponent(a.id)+'/unsuspend',{method:'POST'}).then(function(x){` +
    `if(x.status===200){loadDetail(a.id);loadList(document.getElementById('q').value);}else{err((x.body&&x.body.message)||"Unsuspend failed.");}});};}` +
    `var rb=document.getElementById('detail').querySelectorAll('button[data-revoke]');` +
    `for(var j=0;j<rb.length;j++){rb[j].onclick=function(){` +
    `var d=this.getAttribute('data-revoke');` +
    `if(!confirm("Revoke device "+d+"? It loses Pro immediately."))return;` +
    `api('/v1/devices?account_id='+encodeURIComponent(a.id)+'&device_id='+encodeURIComponent(d),{method:'DELETE'}).then(function(x){` +
    `if(x.status===204){loadDetail(a.id);}else{err("Revoke failed.");}});};}` +
    `});};` +
    `})();</script></body></html>`
  );
}

/**
 * Email-link callback page. Supabase delivers the verified session in the
 * URL FRAGMENT (#access_token= - &refresh_token= - ), which never reaches a
 * server  -  so this page reads it in the browser and posts it (plus the link
 * id from the path) to the completion endpoint. The desktop is already
 * polling and signs in by itself from there.
 */
export function callbackPage(linkId: string, completePath: string): string {
  const safe = linkId.replace(/[^A-Za-z0-9_-]/g, "");
  return shell(
    "Sign in",
    `<h1>Signing you in - </h1>` +
      `<p class="pill"><span class="dot" aria-hidden="true"></span><span class="muted" id="status">Finishing up  -  keep this tab open for a moment.</span></p>` +
      `<script>(function(){` +
      `var status=function(t){document.getElementById('status').textContent=t;};` +
      `var q=new URLSearchParams(location.search);` +
      `var h=new URLSearchParams((location.hash||"").replace(/^#/,""));` +
      `if(/otp_expired|access_denied/.test(location.hash||"")){` +
      `status('That sign-in link expired or was already used. Start again from the Keres app to get a fresh one.');return;}` +
      `var body={link_id:'${safe}',` +
      `access_token:h.get('access_token')||'',refresh_token:h.get('refresh_token')||'',` +
      `token_hash:q.get('token_hash')||'',token:q.get('token')||'',type:q.get('type')||h.get('type')||'magiclink'};` +
      `if(!body.access_token&&!body.token_hash&&!body.token){` +
      `status('This page needs the sign-in details from your email link. Open the link in this browser, or start again from the Keres app for a fresh one.');return;}` +
      `fetch('${completePath}',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)})` +
      `.then(function(r){return r.json();})` +
      `.then(function(b){` +
      `if(b&&b.ok){status('You are signed in  -  return to the Keres app.');}` +
      `else{status((b&&b.message)||'This sign-in link is invalid or expired. Start again from the Keres app.');}` +
      `})` +
      `.catch(function(){status('Could not reach the sign-in service. Check your connection, then reload this page.');});` +
      `})();</script>`,
  );
}
