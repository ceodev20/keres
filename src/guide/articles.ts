/**
 * Embedded user guide (Help → Guide). Articles are plain-language,
 * numbered steps that name the exact on-screen labels — verified against
 * the components, not written from memory. Screenshots come from
 * `npm run guide:shots` (real components, fixture data) and are imported
 * statically so a missing image breaks the build instead of the page.
 */

import shotAccount from "../assets/guide/guide-account-card.png";
import shotDiagnostics from "../assets/guide/guide-diagnostics.png";
import shotHome from "../assets/guide/guide-home.png";
import shotIntegrations from "../assets/guide/guide-integrations-card.png";
import shotKoofr from "../assets/guide/guide-koofr-card.png";
import shotNewTask from "../assets/guide/guide-new-task-dialog.png";
import shotProfiles from "../assets/guide/guide-profiles.png";
import shotRecordings from "../assets/guide/guide-workflows-recordings.png";
import shotSchedules from "../assets/guide/guide-workflows-schedules.png";
import shotTasks from "../assets/guide/guide-workflows-tasks.png";
import shotUpgrade from "../assets/guide/guide-upgrade-modal.png";

export interface GuideShot {
  src: string;
  alt: string;
  caption: string;
}

export interface GuideSection {
  heading: string;
  steps: string[];
  shot?: GuideShot;
}

export interface GuideArticle {
  id: string;
  title: string;
  blurb: string;
  sections: GuideSection[];
}

export const GUIDE_ARTICLES: GuideArticle[] = [
  {
    id: "start",
    title: "Start here: the Keres loop",
    blurb:
      "Keres gives every job its own isolated browser, records what you do once, then repeats it — on demand or on a schedule. This is the whole product in four moves.",
    sections: [
      {
        heading: "The loop",
        steps: [
          "Create a profile — a separate, persistent browser with its own cookies, logins, and storage. Nothing leaks between profiles.",
          "Record a workflow — click through the job once in the live browser. Keres saves every step.",
          "Replay it any time from the Recordings tab, or save it as a task.",
          "Put the task on a schedule and it runs by itself — pause, resume, or run it now whenever you like.",
        ],
        shot: {
          src: shotHome,
          alt: "Keres home page with profile cards and quick actions",
          caption: "Home: your profiles, quick actions, and engine status at a glance.",
        },
      },
      {
        heading: "Free vs Pro in one line",
        steps: [
          "Everything above — profiles (3 on Free), recording, replays, tasks, schedules — is free, forever, on this machine.",
          "Pro ($29/mo) adds the hardened Camoufox browser, unlimited profiles, unlimited integration runs, and cross-device backup sync.",
          "Paywalled features are always visible with a Pro badge. You only meet the upgrade screen when you try to use one.",
        ],
      },
    ],
  },
  {
    id: "profiles",
    title: "Browser profiles",
    blurb:
      "A profile is a full browser that remembers. Create one per client, project, or login — each stays completely separate.",
    sections: [
      {
        heading: "Create and launch",
        steps: [
          "Open Profiles and press New Profile. Give it a name and pick what it is for — Keres handles the technical setup.",
          "Pick a browser engine if you care: Chromium, Firefox, or Camoufox (the hardened choice, Pro). Most people never need to change this.",
          "Press Launch on the profile card. A real browser window opens, already logged-in where you left it.",
          "Free includes 3 profiles. Need more — unlimited — with Pro.",
        ],
        shot: {
          src: shotProfiles,
          alt: "Profiles page listing two browser profiles",
          caption: "Profiles: isolated browsers. Launch one and it opens ready to work.",
        },
      },
      {
        heading: "What stays separate",
        steps: [
          "Cookies, logins, local storage, extensions, and history live inside the profile folder.",
          "Deleting a profile deletes its browser data. There is no undo — Keres asks twice.",
          "Back up important profiles from the Backups page before big changes.",
        ],
      },
    ],
  },
  {
    id: "record",
    title: "Record a workflow",
    blurb:
      "Doing a repetitive browser job? Do it once while Keres watches, and it becomes a replayable workflow.",
    sections: [
      {
        heading: "Capture a flow",
        steps: [
          "Open Workflows → the Recordings tab and press Record.",
          "A small Workflow Recorder window appears. Drag it anywhere — it works while you browse.",
          "If it asks, choose which profile to record in. If that browser is not running, press Launch right there in the recorder.",
          "Use the browser normally: open pages, click, type, extract numbers or text. Each action is saved as a step.",
          "Name the recording at the top, press Save, and it appears in the Recordings tab with its step count and duration.",
        ],
        shot: {
          src: shotRecordings,
          alt: "Recordings tab with one captured workflow and a Record button",
          caption: "Recordings: raw captures. Press Replay to run one, or save it as a task.",
        },
      },
      {
        heading: "The recorder's tools",
        steps: [
          "Steps lists everything captured, in order. Select rows to wrap them in a Repeat block; drag rows to reorder; edit or remove any step.",
          "One Add button holds every tool, grouped into Standard and Advanced. AI decides, Conditions and Extract live only there — picking one opens its dedicated editor.",
          "Extract saves page text for reading, or the page HTML source for Script parsing: save the HTML into a variable, then a Script turns it into names, links, rows — verified before it becomes a step.",
          "Script handles file and data work — describe it in plain English and Generate: the AI writes the script and proves it against your live values, usually arriving verified. Generate needs a connected AI provider; Verify runs on this machine and is always free.",
          "Run another recording replays a saved flow right inside this one. Conditions adds if/otherwise branches with the same tools plus whole-page reads and uploads.",
          "AI decides marks the steps that need judgment — a popup moved, a list reordered. Those need a connected AI provider; everything else replays free.",
          "AI repairs sets how many times the AI may fix a broken step per replay (Up to 5, Up to 3, Up to 10, or Off).",
          "Play replays the steps right in the editor without saving — the fastest way to check a flow. Load brings back a previous recording.",
          "Recording across tabs? The tab switcher moves the recorder without adding a step — recorded tab switches stay part of the flow itself.",
        ],
      },
      {
        heading: "Pages that change",
        steps: [
          "Some steps need judgment — a popup moved, a list reordered. Those become AI-decide steps.",
          "AI-decide steps need a connected AI provider (one API key, kept in this machine's vault). Without one, the rest still replays free.",
          "After a replay, Keres can save the AI's proven actions as plain reusable steps — press “Save this run's AI work as reusable steps”.",
        ],
      },
    ],
  },
  {
    id: "tasks",
    title: "Tasks and schedules",
    blurb:
      "A recording is raw material; a task is the finished unit — named, runnable now, and schedulable.",
    sections: [
      {
        heading: "From recording to task",
        steps: [
          "Press New task (top of Workflows, or inside the New-task dialog pick Record new to capture first).",
          "Give it a name, choose the recording it replays, and optionally switch on Run on a schedule.",
          "Ready tasks wait under Saved; scheduled ones show their next run time under Scheduled.",
          "Run any task now with the play button. Pause, resume, duplicate, or delete from the row.",
        ],
        shot: {
          src: shotNewTask,
          alt: "New task dialog with name, recording picker, and schedule switch",
          caption: "New task: name it, attach a recording, optionally schedule it.",
        },
      },
      {
        heading: "Schedules run themselves",
        steps: [
          "Open the Schedules tab to see everything that runs on its own, with next-run times.",
          "Pause a schedule without deleting it; resume when ready. Manual runs never disturb the cadence.",
          "After each run, choose Notify on finish to have results delivered — to Keres, or to Slack and email via integrations.",
        ],
        shot: {
          src: shotSchedules,
          alt: "Schedules tab listing automatic tasks",
          caption: "Schedules: every task that runs on its own, pausable anytime.",
        },
      },
      {
        heading: "Replays are honest about cost",
        steps: [
          "Rows marked Run free use no AI at all. Others name exactly how many AI steps they need.",
          "Every run streams a live log, then a short summary: what finished, what the AI fixed, and what it cost — if anything.",
        ],
        shot: {
          src: shotTasks,
          alt: "Tasks tab with a scheduled and a ready task",
          caption: "Tasks: run now or on schedule. Free replays are labeled as such.",
        },
      },
    ],
  },
  {
    id: "providers",
    title: "Connect an AI provider",
    blurb:
      "One key unlocks the smart parts: AI-decide steps, page-change repairs, and scheduled replays that think.",
    sections: [
      {
        heading: "Add your key",
        steps: [
          "On Workflows, press Connect AI provider (or Add provider once one is connected).",
          "Pick your provider — OpenRouter, Google, DeepSeek, Ollama, or a custom endpoint — and paste its API key.",
          "Pick the model for that provider from the dropdown. The key is stored in this machine's credential vault and never displayed again.",
          "The provider card at the top of Workflows turns into “AI is connected”. Click a provider chip any time to change its key or model.",
        ],
        shot: {
          src: shotTasks,
          alt: "Workflows page with the connected AI provider card on top",
          caption: "The provider card fuels AI steps. Click a provider chip to update its key.",
        },
      },
      {
        heading: "If the AI misbehaves",
        steps: [
          "A 402-style error means the provider account is out of credit — top it up there, not here.",
          "If a page changed, replays repair their own selectors and tell you what they fixed.",
          "Local options (Ollama on this machine) need their server running — Keres says so plainly if it cannot reach it.",
        ],
      },
    ],
  },
  {
    id: "integrations",
    title: "App integrations and the free trial",
    blurb:
      "Finished work should land where people look: Slack, Gmail, Sheets, Notion, GitHub. Connecting is free — you get 10 runs a month before Pro.",
    sections: [
      {
        heading: "Connect a service",
        steps: [
          "Open Settings → Integrations. Save your Composio project key once (dashboard → Platform → your project → API Keys).",
          "Press Connect on any service — Slack, Gmail, GitHub, Notion, and more. Browser sign-in opens automatically; key-based services ask inline.",
          "Use Test connection any time to check the link. Disconnect or pause accounts individually.",
        ],
        shot: {
          src: shotIntegrations,
          alt: "Integrations card with a connected Slack account and the free-runs meter",
          caption: "Integrations: connect free, watch the runs meter, upgrade when it runs out.",
        },
      },
      {
        heading: "The free trial, plainly",
        steps: [
          "Every month includes 10 integration runs. The card always shows what is left and when it resets.",
          "Reads are never counted — only actual runs.",
          "At zero, the next run opens the upgrade screen instead of failing. Pro is unlimited.",
          "Set up before the trial existed? Those connections keep running unlimited — nothing you built is taken away.",
        ],
        shot: {
          src: shotUpgrade,
          alt: "Upgrade prompt offering sign-in then Pro",
          caption: "The upgrade moment: create your account with one email link, then go Pro.",
        },
      },
    ],
  },
  {
    id: "sync",
    title: "Backup sync with Koofr",
    blurb:
      "Keep copies of your backups in your own Koofr storage. Manual by design — Keres never uploads on its own.",
    sections: [
      {
        heading: "Link and back up",
        steps: [
          "Open Settings → Backup sync. Create a free Koofr account if needed, then generate an app password there (Preferences → App passwords, named “Keres”).",
          "Paste your Koofr email and the app password, then Connect Koofr. Linking needs Pro; the card says so up front.",
          "Press Back up to Koofr. Large profiles take a few minutes — the snapshot is prepared first, then uploaded. The page stays usable.",
          "Everything lands in your “Keres Backups” folder. Download any backup and restore it from the Backups page.",
        ],
        shot: {
          src: shotKoofr,
          alt: "Backup sync card linked to Koofr with two stored backups",
          caption: "Backup sync: manual uploads to your own storage, downloads when needed.",
        },
      },
      {
        heading: "If an upload fails",
        steps: [
          "Keres names the real reason — a rejected login means generate a fresh app password (it is not your Koofr login password).",
          "HTTP 507 means your Koofr storage is full — clear space there and retry.",
          "Use Test connection first: if the link is healthy, the problem is the transfer, not your credentials.",
        ],
      },
    ],
  },
  {
    id: "account",
    title: "Account, Pro, and leaving",
    blurb:
      "The Keres account is optional — browsing and automation never need it. It exists for Pro, sync, and your devices.",
    sections: [
      {
        heading: "Sign in and upgrade",
        steps: [
          "Open Settings → Keres account and press Email me a sign-in link. No password — the link signs you in, creating the account on first use.",
          "Press Upgrade to Pro ($29/mo) to check out. Pro unlocks by itself when payment clears — or press Refresh.",
          "You can start the same flow from any upgrade screen: it signs you in first, then upgrades, without losing your place.",
        ],
        shot: {
          src: shotAccount,
          alt: "Account card with sign-in form and pricing table",
          caption: "Account: optional sign-in, the full price table, and device management.",
        },
      },
      {
        heading: "Sign out vs disconnect",
        steps: [
          "Sign out ends this device's account session and drops it to Free. Profiles, logins, integrations, and keys stay on the machine.",
          "Disconnect everything (below sign-out) forgets the session plus every integration credential: Composio key, Koofr link, AI keys.",
          "Profiles, tasks, recordings, and backups are never touched by either — delete those where they live.",
          "Server-side grants outlive both: remove the device's connections in Composio and delete the Keres app password in Koofr for the full effect.",
        ],
      },
    ],
  },
  {
    id: "diagnostics",
    title: "Engines and diagnostics",
    blurb:
      "The technical basement: browser engines, live runtimes, logs, and cleanup. Most users never need it — it is here when you do.",
    sections: [
      {
        heading: "Engines and runtimes",
        steps: [
          "Diagnostics lists Chromium, Firefox, and Camoufox with their versions and where each came from.",
          "Camoufox (hardened, Pro) installs from here; the other two are free.",
          "Launch a temporary runtime to inspect a live browser protocol-level, or watch Live instances while profiles run.",
        ],
        shot: {
          src: shotDiagnostics,
          alt: "Diagnostics page with engine banners and maintenance cards",
          caption: "Diagnostics: engines, live runtimes, logs, and cleanup in one place.",
        },
      },
      {
        heading: "Keep the machine lean",
        steps: [
          "Browser caches regrow into gigabytes: press Clean now to sweep regenerable caches. Logins and history are kept.",
          "Logging controls the app log's verbosity — quieter levels stay smaller on disk.",
          "If something looks wrong, the audit log at the bottom records what the app did, without secrets.",
        ],
      },
    ],
  },
  {
    id: "developers",
    title: "Developers: SDK, Playwright, MCP, and CLI",
    blurb:
      "Four ways into the same local Keres runtime. Pick the one that matches your tools - they all use the same profiles, sessions, and permissions.",
    sections: [
      {
        heading: "Pick your surface",
        steps: [
          "Keres SDK - easiest for new scripts. Install @keres/sdk with npm, or keres-sdk with pip.",
          "Stock Playwright - keep existing Playwright code and connect it to a Keres profile. No Keres package needed.",
          "MCP - let an AI assistant drive Keres through tool calls, limited by a permission preset you choose.",
          "CLI - script Keres itself from a terminal, including headless runs and JSON output.",
          "Everything runs on this machine. Set it up once in Settings -> Developer automation, and in Settings -> AI access (MCP) for agents.",
        ],
      },
      {
        heading: "Turn it on and copy the token",
        steps: [
          "Open Settings -> Developer automation and switch Enabled on. Wait until the status reads Running.",
          "Press Show token, then Copy. The same token authorizes the SDK, stock Playwright, and the gateway; treat it like a password.",
          "For AI agents, open Settings -> AI access (MCP), switch Enabled on, and choose Observe only, Browse & interact, or Fully automate.",
          "Keep Developer automation on while a script or agent is connected. Turning it off closes every client connection.",
          "If a token was shared by mistake, press New token and reconnect your clients with the new value.",
        ],
      },
      {
        heading: "Keres SDK: the shortest path",
        steps: [
          "JavaScript: npm install @keres/sdk. Python: pip install keres-sdk.",
          'Connect with keres.connect({ profile: "my-profile-id" }) in JavaScript, or keres.connect({"profile": "my-profile-id"}) in Python. Use the exact id shown on the Profiles page.',
          'Use familiar calls: browser.newPage(), page.goto("https://example.com"), page.getByRole("button", { name: "Sign in" }).click(), and page.locator("#email").fill("me@example.com").',
          "Manage Keres without leaving the SDK: keres.profiles.list(), create(), launch(), and stop(); keres.sessions.list(); keres.workflows.list(), get(), and replay().",
          "Pass endpoint and token once in connect, or set KERES_GATEWAY_ENDPOINT and KERES_GATEWAY_TOKEN so scripts stay clean.",
          "browser.close() disconnects only. The profile and its data stay in Keres and can be launched again later.",
        ],
      },
      {
        heading: "Stock Playwright: keep your existing code",
        steps: [
          "Install normal Playwright: npm install playwright (or use playwright-python, @playwright/test, and so on).",
          'Connect with chromium.connect("ws://127.0.0.1:9379/playwright?profile=my-profile", { headers: { Authorization: "Bearer YOUR_TOKEN" } }).',
          "Use browser.contexts()[0] for the profile context, then page.goto and your usual locators exactly as before.",
          "The profile is required in the URL. Copy the exact Playwright endpoint from Settings -> Developer automation so the port and profile id are correct.",
          "Keres speaks Playwright's own client/server protocol here, so this route does not need a Keres client package.",
        ],
      },
      {
        heading: "MCP: give an AI controlled access",
        steps: [
          "Open Settings -> AI access (MCP) and switch Enabled on. Use Let your AI do it (easiest): copy the setup prompt and paste it into your AI client.",
          "Prefer manual setup? Give the client the server URL (default http://127.0.0.1:9378/mcp), the access token, and the JSON config from Set it up myself.",
          "Ask the agent to list Keres tools, open a profile, snapshot a page, click, or fill. Command-line MCP clients can use keres --mcp-stdio.",
          "Start with Observe only or Browse & interact. Fully automate adds scripts, cookies, and storage - choose it only for agents you trust.",
          "MCP never adopts a desktop-user browser silently. The agent opens its own session against the profiles you allow.",
        ],
      },
      {
        heading: "CLI: script Keres from a terminal",
        steps: [
          "Run keres with no arguments for an interactive menu, or use resource and action commands directly.",
          'Profiles: keres profile list, keres profile create "Client A", keres profile open "Client A", keres profile stop "Client A".',
          'Sessions: keres session open --profile "Client A", then keres session snapshot --profile "Client A" or keres session evaluate --profile "Client A" --script "document.title".',
          "Automation: keres agent list, keres task list, keres task run NAME, and keres schedule list.",
          "Use --output json for scripts and --yes for unattended runs. Exit codes are stable: 0 success, 3 not found, 4 permission denied, 5 runtime error.",
        ],
      },
      {
        heading: "When a connection fails",
        steps: [
          "Connection refused: Developer automation (or AI access) is off, still Starting, or the Keres app is not running.",
          "Unauthorized: copy the token again. New token invalidates every old client, so reconnect afterward.",
          "Profile not found: use the exact name or id from the Profiles page. The Playwright endpoint needs the profile in its URL.",
          "Wrong port: change Local port under Settings -> Developer automation, then update the endpoint. SDK, Playwright, and gateway all move together.",
          "Unsupported action: some Playwright methods are deliberately not emulated. Check docs/compatibility/PLAYWRIGHT_API_MATRIX.md, or use the SDK or gateway equivalent.",
        ],
      },
    ],
  },
];

export function guideShotNames(): string[] {
  const names = new Set<string>();
  for (const article of GUIDE_ARTICLES) {
    for (const section of article.sections) {
      if (section.shot) names.add(section.shot.src.split("/").pop() ?? "");
    }
  }
  return [...names];
}
