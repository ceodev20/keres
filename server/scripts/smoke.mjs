// Staging smoke test (no secrets; public staging URL only).
// Usage: node scripts/smoke.mjs [base-url]
const B = process.argv[2] || "https://staging-api.keresruntime.com";

async function show(label, res) {
  const text = await res.text();
  console.log(label, "->", res.status, text.slice(0, 200));
  return { status: res.status, text };
}

const health = await show("health", await fetch(B + "/health"));
if (health.status !== 200) process.exit(1);

await show("version", await fetch(B + "/version"));

const signInRes = await fetch(B + "/v1/auth/sign-in", {
  method: "POST",
  headers: { "content-type": "application/json" },
  body: JSON.stringify({ deviceId: "smoke_1", email: "smoke@example.test" }),
});
const link = await signInRes.json();
console.log("sign-in ->", signInRes.status, "id_len=" + String(link.linkId).length);
if (signInRes.status !== 201) process.exit(1);

await show("poll", await fetch(B + "/v1/auth/poll?link_id=" + link.linkId));
await show("entitlements-no-auth", await fetch(B + "/v1/entitlements?account_id=a"));
await show("unknown-route", await fetch(B + "/nope"));
console.log("SMOKE_DONE");
