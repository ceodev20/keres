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
  /** "developer" articles are visibly tagged and kept out of the default
   * first-run path (ADR-070). They remain searchable so links keep working. */
  audience?: "developer";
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
          "Plus ($19/mo) and Pro ($49/mo) add Cloud runs, managed credits, unlimited profiles, and more. Pro also includes one Always-On workspace.",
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
          "Add holds the manual tools (navigation, clicks, typing, extracts, conditions). Use Add logic / AI beside it for a simple condition, a Smart step (Rhai), or an AI step.",
          "Extract saves page text for reading, or the page HTML source for Script parsing: save the HTML into a variable, then a Script turns it into names, links, rows — verified before it becomes a step.",
          "Script handles file and data work — describe it in plain English and Generate: the AI writes the script and proves it against your live values, usually arriving verified. Generate needs a connected AI provider; Verify runs on this machine and is always free.",
          "Run another recording replays a saved flow right inside this one. Conditions adds if/otherwise branches with the same tools plus whole-page reads and uploads.",
          "Add logic / AI opens three choices: a simple condition (no AI), a Smart step (AI writes and proves the logic once; replay is free), or an AI step (the model runs on every replay). The connected AI provider is shown before you add a step.",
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
    title: "Backups in Cloud Files",
    blurb:
      "Keep a copy of your workspace backups in Keres Cloud Files. Manual by design - Keres never uploads on its own.",
    sections: [
      {
        heading: "Upload and restore",
        steps: [
          "Open Backups and create a backup, or use one you already have.",
          "Open Files -> Cloud and upload the .kbackup file into the Backups folder.",
          "On another machine, open Files -> Cloud, download the backup, then restore it from the Backups page.",
          "Cloud Files storage counts against the Cloud Files quota shown on the Cloud page.",
        ],
      },
      {
        heading: "If an upload fails",
        steps: [
          "Keres names the real reason - a quota error means Cloud Files is full; remove files you no longer need.",
          "A network error is a transport problem, not a damaged backup. Retry when the connection is back.",
          "Backups are encrypted when you create them with a password; that password is never uploaded.",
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
          "Press Upgrade to Plus ($19/mo) or Pro ($49/mo) to check out. Your plan unlocks by itself when payment clears - or press Refresh.",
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
          "Disconnect everything (below sign-out) forgets the session plus every integration credential: Composio key and AI keys.",
          "Profiles, tasks, recordings, and backups are never touched by either — delete those where they live.",
          "Server-side grants outlive both: remove the device's connections in Composio for the full effect.",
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
    audience: "developer",
    title: "Developers: MCP and Webhooks",
    blurb:
      "Two focused ways to connect Keres to external tools: MCP for AI agents and Webhooks for event-driven tasks.",
    sections: [
      {
        heading: "Turn on Developer Mode",
        steps: [
          "Open Settings and turn on Developer Mode under Advanced (for developers).",
          "Developer Mode reveals AI access (MCP) and Webhooks & app events. Nothing else is needed for normal use.",
          "Keep Developer Mode off when you are not connecting external tools.",
        ],
      },
      {
        heading: "AI access with MCP",
        steps: [
          "Open Settings -> AI access (MCP) and switch Enabled on.",
          "Use Let your AI do it (easiest): copy the setup prompt and paste it into your AI client.",
          "Prefer manual setup? Copy the server URL, access token, and JSON config from Set it up myself.",
          "Choose Observe only, Browse & interact, or Fully automate to control what agents may do.",
          "MCP never adopts a desktop-user browser silently. The agent opens its own session against the profiles you allow.",
        ],
      },
      {
        heading: "Webhooks and app events",
        steps: [
          "Open Settings -> Webhooks & app events and choose New event trigger.",
          "Pick the task, then choose an app such as Gmail, Slack, Shopify, or GitHub. Connect the account if needed.",
          "Choose the event, capture a sample, and insert its fields into your recorded steps.",
          "For tools not listed, choose Custom webhook and copy the one-time URL into the sending app.",
          "Activate the trigger. Events run the task in Cloud and pass fields as {{trigger.field}} values.",
        ],
      },
      {
        heading: "When a connection fails",
        steps: [
          "MCP connection refused: AI access is off, still starting, or Keres is not running.",
          "Unauthorized: copy the MCP token again. New token invalidates old clients.",
          "App event not firing: check the trigger is Active, the connected account is healthy, and the task is synced to Cloud.",
          "Custom webhook not firing: confirm the URL was copied completely and the trigger is Active.",
          "Event fields missing: capture a fresh sample and re-check the field names used in your steps.",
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
