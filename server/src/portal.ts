// Tiny static portal pages served directly by the Worker (no build step,
// no framework). Plain language, no jargon: the user only ever sees
// "check your inbox" and "you're signed in".

function shell(title: string, body: string): string {
  return `<!doctype html><html lang="en"><head><meta charset="utf-8">` +
    `<meta name="viewport" content="width=device-width,initial-scale=1">` +
    `<title>${title} — Keres</title>` +
    `<style>body{font-family:system-ui,sans-serif;max-width:32rem;margin:4rem auto;padding:0 1rem;color:#1a1a1a}` +
    `.ok{color:#0a7a2f}.muted{color:#666;font-size:.9rem}</style></head>` +
    `<body>${body}</body></html>`;
}

/** Status page the desktop opens: "check your inbox", auto-continues. */
export function signInPage(linkId: string, pollPath: string): string {
  const safe = linkId.replace(/[^A-Za-z0-9_-]/g, "");
  return shell(
    "Sign in",
    `<h1>Check your inbox</h1>` +
      `<p>We emailed you a sign-in link. Open it on any device — this page continues by itself.</p>` +
      `<p class="muted" id="status">Waiting…</p>` +
      `<script>(function(){var n=0;var t=setInterval(async function(){` +
      `n++;if(n>150){clearInterval(t);document.getElementById('status').textContent='Still waiting — if you already signed in, you can close this tab and return to the app.';return;}` +
      `try{var r=await fetch('${pollPath}?link_id=${safe}');var b=await r.json();` +
      `if(b.status==='complete'){clearInterval(t);` +
      `document.getElementById('status').innerHTML='<span class=ok>You are signed in — return to the Keres app.</span>';}}catch(e){}` +
      `},2000);})();</script>`,
  );
}

/** Landing page after the email link is verified. */
export function signedInPage(ok: boolean, message: string): string {
  const safe = message.replace(/[<>&"]/g, "");
  return shell(
    "Signed in",
    ok
      ? `<h1 class="ok">You are signed in</h1><p>Return to the Keres app — it picks this up automatically.</p>`
      : `<h1>Sign-in didn't work</h1><p>${safe}</p><p class="muted">Start again from the Keres app to get a fresh link.</p>`,
  );
}

/** Landing page after a successful Lemon Squeezy purchase. */
export function billingSuccessPage(): string {
  return shell(
    "Welcome to Pro",
    `<h1 class="ok">Welcome to Keres Pro</h1>` +
      `<p>Your payment went through. Return to the Keres app and press Refresh on your account — Pro unlocks within a minute.</p>`,
  );
}
