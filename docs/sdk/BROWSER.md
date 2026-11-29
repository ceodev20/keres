# SDK — browser and profiles

```ts
import { keres } from "@keres/sdk";

const browser = await keres.connect({
  profile: "Client A",
  // endpoint/token optional; resolved from env or the desktop endpoint file
});

const page = await browser.newPage();
await page.goto("https://example.com");
await page.getByRole("button", { name: "Sign in" }).click();
await browser.close(); // disconnects; the Keres profile keeps running
```

`connect` requires an explicit profile. It attaches to one Keres session, not a
new browser process. `close()` disconnects the automation client only.

## Profiles

```ts
await keres.profiles.list();
await keres.profiles.get("profile_123");
await keres.profiles.create({ name: "Client A", engine: "chromium" });
await keres.profiles.update("profile_123", { name: "Client B" });
await keres.profiles.launch("profile_123");
await keres.profiles.stop("profile_123");
await keres.profiles.delete("profile_123", true);
```

## Sessions and workflows

```ts
await keres.sessions.list();
await keres.sessions.close("session_123");

await keres.workflows.list();
await keres.workflows.get("hrec_123");
await keres.workflows.replay({ recordingId: "hrec_123", profileId: "profile_123" });
```

## Pages

`Page` follows Playwright's shape for navigation, locators, clicks, typing,
selects, waits, screenshots, and evaluation. The gateway's
`automation.capabilities` reports honest per-engine support.

```ts
const capabilities = await browser.capabilities();
const pages = browser.pagesList();
await browser.closePage(pageId);
```

## Cloud browser caveat

The local SDK drives local profiles. Cloud machines currently expose a secured
remote-login (noVNC) session and cloud task execution, not a direct CDP/BiDi
WebSocket. Use `KeresCloudClient.remoteLogin()` to operate a cloud browser
interactively; use `runNow()`/schedules for unattended work. Direct Playwright
attachment to a cloud profile is not part of this build.
