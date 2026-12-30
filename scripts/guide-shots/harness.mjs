import { productFixtures } from "./product-fixtures.mjs";

/**
 * Guide screenshot harness (fixtures + browser init script).
 *
 * The Tauri bridge is stubbed inside headless Chromium so the REAL
 * components render with fixture data: same markup, same CSS as the app.
 * Nothing here ships to users — the runner inlines the init script via
 * Playwright's addInitScript and saves PNGs under src/assets/guide/.
 *
 * Fixture values mirror the unit-test mocks (neutral demo data, never
 * secrets). If a screen renders empty/broken, add the missing command to
 * FIXTURES — the runner prints every unhandled command.
 */

const CONFIG = {
  schemaVersion: 4,
  application: { windowTitle: "Keres", theme: "light", language: "en" },
  runtime: { runtimeDir: "runtimes" },
  storage: { dataDir: null, cacheDir: null, logDir: null },
  logging: { level: "info", maxFileSizeBytes: 5242880, maxFiles: 10 },
  update: { enabled: true, channel: "stable", checkOnStartup: true, feedUrl: "" },
  mcp: { enabled: true, port: 9378, defaultPreset: "browse_and_interact" },
  gateway: { enabled: true, port: 9379 },
  developerAccess: { developerMode: false, showEndpoints: false },
  account: { backendUrl: "" },
  autonomy: {
    preset: "automatic",
    notifyOnCompletion: true,
    notifyOnFailure: true,
    reportChannels: [],
  },
};

const PROFILES = [
  {
    id: "profile_work",
    name: "Work",
    engine: "chromium",
    environment: "standard",
    network: { mode: "direct", proxy: null, dnsMode: "automatic" },
    startupUrl: null,
    headless: false,
    autoRestart: false,
    status: "STOPPED",
    runtimeId: null,
    error: null,
    dataDir: "C:\\Keres\\profiles\\profile_work",
    createdAtMs: 1790000000000,
    updatedAtMs: 1790000000000,
  },
  {
    id: "profile_personal",
    name: "Personal",
    engine: "gecko",
    environment: "standard",
    network: { mode: "direct", proxy: null, dnsMode: "automatic" },
    startupUrl: null,
    headless: false,
    autoRestart: false,
    status: "STOPPED",
    runtimeId: null,
    error: null,
    dataDir: "C:\\Keres\\profiles\\profile_personal",
    createdAtMs: 1790000000000,
    updatedAtMs: 1790000000000,
  },
];

const RECORDING = {
  schemaVersion: 2,
  recordingId: "hrec_guide_demo",
  name: "Morning price check",
  profileId: "profile_work",
  engine: "chromium",
  status: "completed",
  createdAtMs: 1790000000000,
  updatedAtMs: 1790001000000,
  durationMs: 42000,
  steps: [
    {
      seq: 1,
      kind: "navigate",
      label: null,
      selector: null,
      locator: null,
      tag: null,
      role: null,
      name: null,
      text: null,
      value: null,
      url: "https://shop.example.com",
      variable: null,
      attribute: null,
      key: null,
      condition: null,
      resilience: null,
      pageUrl: null,
      frameSelector: null,
      meta: {},
    },
    {
      seq: 2,
      kind: "fill",
      label: null,
      selector: null,
      locator: { role: "searchbox", name: "Search products" },
      tag: null,
      role: null,
      name: null,
      text: null,
      value: "headphones",
      url: null,
      variable: "query",
      attribute: null,
      key: null,
      condition: null,
      resilience: null,
      pageUrl: null,
      frameSelector: null,
      meta: {},
    },
    {
      seq: 3,
      kind: "click",
      label: null,
      selector: null,
      locator: { role: "button", name: "Search" },
      tag: null,
      role: null,
      name: null,
      text: null,
      value: null,
      url: null,
      variable: null,
      attribute: null,
      key: null,
      condition: null,
      resilience: null,
      pageUrl: null,
      frameSelector: null,
      meta: {},
    },
    {
      seq: 4,
      kind: "extract",
      label: null,
      selector: null,
      locator: { role: "heading", name: "Price" },
      tag: null,
      role: null,
      name: null,
      text: null,
      value: null,
      url: null,
      variable: "price",
      attribute: null,
      key: null,
      condition: null,
      resilience: null,
      pageUrl: null,
      frameSelector: null,
      meta: {},
    },
  ],
};

const DESCRIBE_AGENT = {
  id: "agent_e2e",
  name: "Keres E2E",
  description: "",
  profileId: "profile_work",
  providerId: "openrouter",
  model: "openai/gpt-4o-mini",
  permissionPreset: "browse_and_interact",
  approvalPolicy: "balanced",
  createdAtMs: 1790000000000,
  updatedAtMs: 1790000000000,
};

const DESCRIBE_EXECUTION = {
  executionId: "exec_e2e",
  agentId: "agent_e2e",
  agentName: "Keres E2E",
  goal: "Download the latest invoice and summarise it",
  status: "completed",
  startedAtMs: 1790000000000,
  finishedAtMs: 1790000020000,
  steps: [],
  resultSummary: "Done.",
  runLog: [],
  failure: null,
  usage: { inputTokens: 10, outputTokens: 5, modelCalls: 1, unmeasuredCalls: 0 },
  model: "openai/gpt-4o-mini",
  provider: "openrouter",
  costMicroUsd: 100,
  costExact: true,
};

const DESCRIBE_RECORDING = {
  schemaVersion: 1,
  recordingId: "rec_e2e",
  sourceExecutionId: "exec_e2e",
  agentId: "agent_e2e",
  agentName: "Keres E2E",
  profileId: "profile_work",
  engine: "chromium",
  goal: "Download the latest invoice and summarise it",
  status: "completed",
  recordedAtMs: 1790000000000,
  startedAtMs: 1790000000000,
  finishedAtMs: 1790000020000,
  durationMs: 20000,
  steps: [
    { seq: 1, tool: "navigate", status: "completed", errorCode: null, durationMs: 10 },
    { seq: 2, tool: "click", status: "completed", errorCode: null, durationMs: 10 },
    { seq: 3, tool: "get_text", status: "completed", errorCode: null, durationMs: 10 },
  ],
};

const DESCRIBE_TASK = {
  id: "task_e2e",
  name: "Invoice task",
  status: "ready",
  executionTarget: "recording",
  recordingId: "rec_e2e",
  agentId: "agent_e2e",
  goal: "Download the latest invoice and summarise it",
  instructions: "",
  description: "",
  priority: "normal",
  outputPolicy: "save_result",
  constraints: {},
  retry: { maxAttempts: 1, backoffMs: 5000 },
  dependsOn: [],
  version: 1,
  createdAtMs: 1790000000000,
  updatedAtMs: 1790000000000,
  schemaVersion: 3,
};

const TASKS = [
  {
    id: "task_sheet_report",
    name: "Weekday sheet report",
    description: "Replays the morning scrape and saves new rows to the team sheet.",
    agentId: "agent_1",
    goal: 'Replay "Morning price check" and save new rows',
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    delivery: null,
    executionTarget: "recording",
    constraints: {},
    retry: { maxAttempts: 3, backoffMs: 5000 },
    dependsOn: [],
    schedule: {
      kind: "daily",
      timezone: "UTC",
      utcOffsetMinutes: 0,
      hour: 8,
      minute: 30,
      paused: false,
      nextRunAtMs: 1790100000000,
      triggerCount: 12,
      schemaVersion: 1,
    },
    status: "scheduled",
    version: 3,
    createdAtMs: 1789900000000,
    updatedAtMs: 1790000000000,
    schemaVersion: 1,
  },
  {
    id: "task_inbox_scan",
    name: "Inbox scan",
    description: "",
    agentId: "agent_1",
    goal: 'Replay "Morning price check"',
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    delivery: null,
    executionTarget: "recording",
    constraints: {},
    retry: { maxAttempts: 3, backoffMs: 5000 },
    dependsOn: [],
    schedule: null,
    status: "ready",
    version: 1,
    createdAtMs: 1789950000000,
    updatedAtMs: 1789950000000,
    schemaVersion: 1,
  },
];

const PROVIDERS = [
  {
    providerId: "openrouter",
    displayName: "OpenRouter",
    streaming: true,
    configured: true,
    models: [
      { id: "openai/gpt-4o-mini", supportsTools: true, contextWindow: 128000, vision: true },
    ],
    selectedModel: "openai/gpt-4o-mini",
    error: null,
  },
];

function descriptor(engine, source, version) {
  return {
    engine,
    provider: engine,
    source,
    version,
    executable: source === "none" ? null : `C:\\runtime\\${engine}.exe`,
    available: source !== "none",
    protocol: engine === "chromium" ? "cdp" : "bidi",
    capabilities: { capabilities: [] },
    compatibility: {
      compatible: source !== "none",
      engine,
      requiredVersion: engine === "chromium" ? "120" : "128",
      actualVersion: version,
      issues: [],
    },
    platform: "windows",
    architecture: "x86_64",
  };
}

/** variant: "default" | "trial-spent" | "recorder" (seeded in-progress draft). */
export function fixtures(variant = "default") {
  const studio = variant === "studio";
  const trial =
    variant === "trial-spent"
      ? { state: "trial", used: 10, quota: 10 }
      : { state: "trial", used: 3, quota: 10 };
  const profiles = studio
    ? PROFILES.map((profile) =>
        profile.id === "profile_work"
          ? { ...profile, status: "RUNNING", runtimeId: "runtime_e2e" }
          : profile,
      )
    : PROFILES;
  const studioWorkflow = {
    schemaVersion: 1,
    workflowId: "wf_e2e",
    revision: 1,
    name: "Invoice task",
    goal: "Download the latest invoice and summarise it",
    source: { kind: "human" },
    steps: RECORDING.steps,
    variables: [],
    settings: {},
    requirements: {},
    defaultProfileId: "profile_work",
    warnings: [],
    createdAtMs: 1790000000000,
    updatedAtMs: 1790000000000,
  };
  return {
    // --- app bootstrap -------------------------------------------------
    app_info: {
      name: "Keres",
      version: "0.1.0",
      platform: { os: "windows", arch: "x86_64", family: "windows", runtimeDir: "runtimes" },
    },
    app_health: { status: "ok", version: "0.1.0", startedAtMs: 1790000000000 },
    paths_list: [],
    config_get: studio
      ? { ...CONFIG, developerAccess: { ...CONFIG.developerAccess, developerMode: true } }
      : CONFIG,
    notif_refresh: [],
    cloud_sync_profile_catalog: 0,
    tenancy_list: {
      organizations: [
        {
          org: { orgId: "org_demo", name: "Acme Agency", plan: "pro" },
          role: "owner",
          workspaces: [
            {
              workspaceId: "ws_client_a",
              orgId: "org_demo",
              name: "Client A",
              status: "active",
              personal: false,
              availability: null,
              llmRoutingMode: "managed",
              creditBudget: 0,
              role: "owner",
              createdAtMs: 1790000000000,
              updatedAtMs: 1790000000000,
            },
          ],
        },
      ],
    },
    tenancy_credits: {
      wallet: {
        orgId: "org_demo",
        balanceCredits: 42000,
        reservedCredits: 0,
        updatedAtMs: 1790000000000,
      },
      ledger: [],
      lots: [],
    },
    billing_catalog: {
      provider: "freemius",
      configured: true,
      products: [
        {
          sku: "plan_pro",
          kind: "plan",
          name: "Pro",
          priceCents: 2900,
          currency: "usd",
          credits: 10000,
          period: "month",
          workspaceLimit: 5,
          bonusPercent: 0,
        },
        {
          sku: "plan_agency",
          kind: "plan",
          name: "Agency",
          priceCents: 14900,
          currency: "usd",
          credits: 50000,
          period: "month",
          workspaceLimit: 20,
          bonusPercent: 0,
        },
        {
          sku: "pack_10k",
          kind: "pack",
          name: "10,000 credits",
          priceCents: 1000,
          currency: "usd",
          credits: 10000,
          period: "none",
          workspaceLimit: 1,
          bonusPercent: 0,
        },
        {
          sku: "pack_60k",
          kind: "pack",
          name: "60,000 credits",
          priceCents: 5000,
          currency: "usd",
          credits: 60000,
          period: "none",
          workspaceLimit: 1,
          bonusPercent: 20,
        },
        {
          sku: "pack_150k",
          kind: "pack",
          name: "150,000 credits",
          priceCents: 10000,
          currency: "usd",
          credits: 150000,
          period: "none",
          workspaceLimit: 1,
          bonusPercent: 50,
        },
      ],
    },
    billing_checkout: { url: "https://checkout.freemius.com/product/46929/plan/82661/" }, // --- account --------------------------------------------------------
    auth_status: {
      signedIn: false,
      displayLabel: null,
      plan: "free",
      stale: false,
      deviceCount: 0,
      profileCap: 3,
      syncAvailable: false,
      cliAvailable: true,
    },
    auth_backend: {
      mode: "connected",
      url: "https://api.keresruntime.com",
      defaultUrl: "https://api.keresruntime.com",
      envOverride: false,
    },
    // --- profiles ---------------------------------------------------------
    profile_list: profiles,
    profile_launch: studio
      ? profiles.find((profile) => profile.id === "profile_work")
      : PROFILES[0],
    // --- workflows --------------------------------------------------------
    agent_list: variant === "describe" || studio ? [DESCRIBE_AGENT] : [],
    agent_run: {
      executionId: "exec_e2e",
      agentId: "agent_e2e",
      status: "running",
      phase: "running",
    },
    agent_running: [],
    agent_execution_get: DESCRIBE_EXECUTION,
    agent_execution_trace: [],
    recording_list: variant === "describe" || studio ? [DESCRIBE_RECORDING] : [],
    task_create: DESCRIBE_TASK,
    task_activate: DESCRIBE_TASK,
    task_set_schedule: DESCRIBE_TASK,
    task_schedule_preview: [1790100000000, 1790186400000, 1790272800000],
    task_list: TASKS,
    task_attempts: [],
    task_deliveries: [],
    ai_provider_status: PROVIDERS,
    human_recording_list: [RECORDING],
    human_recording_compiled: null,
    workflow_list: studio ? [studioWorkflow] : [],
    workflow_save: studioWorkflow,
    workflow_ensure: studioWorkflow,
    workflow_revisions: [1],
    workflow_get_revision: studioWorkflow,
    workflow_migrate: {
      dryRun: true,
      humanCreated: 0,
      agentCreated: 0,
      existing: 1,
      failed: [],
    },
    human_script_generate: {
      source: "let rows = []; rows",
      syntaxOk: true,
      verified: true,
      hash: "proof_e2e",
      output: "ok",
      providerUsed: "openrouter",
      attempts: 1,
    },
    human_script_verify: { ok: true, output: "ok", hash: "proof_e2e" },
    human_recording_replay_draft: {
      completed: 2,
      total: 2,
      error: null,
      variables: {},
      usage: [],
      costMicroUsd: 0,
      costExact: true,
      promotableAiSteps: [],
    },
    human_recording_capture_script: "(() => 'installed')()",
    human_recording_drain_script:
      "(() => JSON.stringify({events:[],commands:[],visible:true,url:'',title:''}))()",
    human_recording_pause_script: "(() => 'paused')()",
    human_recording_resume_script: "(() => 'resumed')()",
    human_recording_clear_capture_script: "(() => 'cleared')()",
    human_live_tabs: [],
    automation_execute: {
      status: "COMPLETED",
      actionId: "act_e2e",
      data: "installed",
      error: null,
    },
    session_list: studio ? [{ sessionId: "session_e2e", runtimeId: "runtime_e2e" }] : [],
    session_create: { sessionId: "session_e2e", runtimeId: "runtime_e2e" },
    session_pages: studio
      ? [
          {
            pageId: "page_e2e",
            sessionId: "session_e2e",
            nativeId: "target_e2e",
            url: "https://example.com",
            title: "Example",
            state: "ACTIVE",
            createdAtMs: 1790000000000,
            active: true,
          },
        ]
      : [],
    session_create_page: {
      pageId: "page_e2e",
      url: "https://example.com",
      title: "Example",
      active: true,
    },
    // --- integrations ------------------------------------------------------
    integrations_status: { configured: true, health: "healthy", accountCount: 1, keyLen: 32 },
    integrations_trial: trial,
    integrations_accounts: [{ id: "ca_1", toolkit: "slack", status: "active", disabled: false }],
    integrations_toolkits: [
      { slug: "slack", name: "Slack" },
      { slug: "gmail", name: "Gmail" },
      { slug: "github", name: "GitHub" },
      { slug: "notion", name: "Notion" },
    ],
    // --- diagnostics ------------------------------------------------------------
    engine_discover: [
      descriptor("chromium", "managed", "141.0.0"),
      descriptor("gecko", "managed", "153.0.4"),
      descriptor("camoufox", "none", null),
    ],
    runtime_list: [],
    metrics_snapshot: {
      launches: [],
      launchDetail: [],
      starts: [],
      operations: [],
      healthPass: null,
      security: { mcpAuthFailures: 0, gatewayAuthFailures: 0, permissionDenials: 0 },
      agents: {
        started: 0,
        completed: 0,
        partialSuccess: 0,
        failed: 0,
        cancelled: 0,
        timedOut: 0,
        limitReached: 0,
        modelCalls: 0,
        toolCalls: 0,
        retries: 0,
        inputTokens: 0,
        outputTokens: 0,
      },
      collectedAtMs: 0,
    },
    // --- misc --------------------------------------------------------------------
    agent_approvals_list: [],
    agent_running: [],
    environment_get: {
      profileId: "profile_work",
      environmentId: "env_1",
      preset: "standard",
      generatorVersion: 1,
      browser: { userAgent: "Mozilla/5.0", platform: "Win32" },
      os: { name: "Windows", version: "10" },
      display: { width: 1280, height: 860 },
      locale: { language: "en-US", preferences: ["en-US", "en"] },
      timezone: "UTC",
      hardware: { cores: 4, memoryGb: 8 },
      canvas: "noise",
      behavior: {},
      createdAtMs: 1790000000000,
      updatedAtMs: 1790000000000,
    },
    environment_audit: {
      profileId: "profile_work",
      environmentId: "env_1",
      generatedAtMs: 1790000000000,
      checks: [],
    },
    network_get: {
      profileId: "profile_work",
      state: "CONNECTED",
      connection: "direct",
      latencyMs: 42,
      lastCheckedAtMs: 1790000000000,
      error: null,
    },
    mcp_status: {
      enabled: true,
      running: false,
      port: 9378,
      url: "",
      defaultPreset: "browse_and_interact",
      connections: 0,
    },
    mcp_reveal_token: "guide-demo-token-placeholder",
    gateway_status: { enabled: true, running: false, port: 9379, url: "", connections: 0 },
    update_status: {
      currentVersion: "0.1.0",
      channel: "stable",
      enabled: true,
      checkOnStartup: true,
      feedUrlConfigured: false,
      lastCheck: null,
    },
    backup_history: [],
    enterprise_status: { mode: "personal" },
    enterprise_audit_query: [],
    session_list: [],
    ...productFixtures,
  };
}

/**
 * Browser init-script source: light theme, stubbed Tauri internals, fixture
 * router. The v2 JS API talks to `window.__TAURI_INTERNALS__.invoke` (plus
 * `transformCallback`), NOT `window.__TAURI__.core` — stubbing the wrong key
 * is the classic "reading 'invoke' of undefined".
 *
 * Unhandled commands log `__GUIDE_UNHANDLED__:<cmd>` to the console so the
 * runner can report gaps — except `plugin:log|*`, which stays silent (the
 * logger fires on ordinary actions; noise is not a gap).
 */
export function initScriptSource(variant = "default") {
  const data = JSON.stringify(fixtures(variant));
  // The recorder draft persists in localStorage — seeding it puts the
  // floating editor in a realistic mid-capture state (steps + name).
  const draftSeed =
    variant === "recorder" || variant === "studio"
      ? JSON.stringify({
          profileId: "profile_work",
          name: "Morning price check",
          steps: RECORDING.steps,
          tabNames: {},
          nextTabIndex: 1,
          fileCursors: {},
          activePageId: null,
          varValues: { query: "headphones" },
          aiFixBudget: null,
        })
      : null;
  return `
try { window.localStorage.setItem("keres.theme", JSON.stringify({ state: { choice: "light" } })); } catch {}
(function () {
  // Seeded draft (recorder variant only): a JSON string or null.
  const DRAFT_SEED = ${draftSeed === null ? "null" : JSON.stringify(draftSeed)};
  try {
    if (DRAFT_SEED && window.sessionStorage.getItem("__keres_e2e_skip_draft") !== "1") window.localStorage.setItem("keres-human-recorder-draft", DRAFT_SEED);
  } catch {}
try {
  Object.defineProperty(window, "matchMedia", {
    value: () => ({ matches: false, media: "", addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} }),
  });
} catch {}
(function () {
  const FIXTURES = ${data};
  const E2E = (window.__KERES_E2E = window.__KERES_E2E || {});
  E2E.pages = JSON.parse(JSON.stringify(FIXTURES.session_pages || []));
  E2E.events = [];
  E2E.commands = [];
  E2E.automation = [];
  E2E.replaySteps = null;
  E2E.savedWorkflow = null;
  E2E.taskCreate = null;
  E2E.queueEvent = (event) => E2E.events.push(event);
  E2E.queueCommand = (command) => E2E.commands.push(command);
  E2E.addTab = (page) => {
    E2E.pages = E2E.pages.filter((item) => item.pageId !== page.pageId);
    if (page.state === "ACTIVE") {
      E2E.pages = E2E.pages.map((item) => ({ ...item, state: "READY" }));
    }
    E2E.pages.push({ url: "", title: "", state: "READY", ...page });
    return E2E.pages;
  };
  E2E.activateTab = (pageId) => {
    E2E.pages = E2E.pages.map((item) => ({
      ...item,
      state: item.pageId === pageId ? "ACTIVE" : "READY",
    }));
    return E2E.pages;
  };
  E2E.closeTab = (pageId) => {
    E2E.pages = E2E.pages.filter((item) => item.pageId !== pageId);
    if (E2E.pages.length && !E2E.pages.some((item) => item.state === "ACTIVE")) {
      E2E.pages[E2E.pages.length - 1].state = "ACTIVE";
    }
    return E2E.pages;
  };
  E2E.ping = () => ({ pages: E2E.pages, replaySteps: E2E.replaySteps, savedWorkflow: E2E.savedWorkflow, taskCreate: E2E.taskCreate, automation: E2E.automation });
  function assertIpcSteps(steps, label) {
    if (!Array.isArray(steps)) throw { code: "INVALID_ARGS", category: "IPC", message: label + ": steps must be an array", context: null, recoverable: false };
    for (let i = 0; i < steps.length; i += 1) {
      const seq = steps[i] && steps[i].seq;
      if (!Number.isInteger(seq) || seq < 1 || seq > 4294967295 || seq !== i + 1) {
        throw { code: "INVALID_ARGS", category: "IPC", message: label + ": invalid seq " + String(seq) + " at " + i, context: null, recoverable: false };
      }
    }
  }
  const callbacks = new Map();
  const eventListeners = new Map();
  let nextCallbackId = 1;
  E2E.emit = (eventName, payload) => {
    const handlers = eventListeners.get(eventName) || [];
    for (const id of handlers) {
      const callback = callbacks.get(id);
      if (typeof callback === "function") {
        try { callback({ event: eventName, id, payload }); } catch (error) { console.error("E2E emit handler failed", error); }
      }
    }
  };
  async function invoke(cmd, args) {
    if (cmd === "plugin:opener|open_url" || cmd === "plugin:shell|open") return null;
    if (cmd === "plugin:event|listen") {
      const eventName = args && args.event;
      const handlerId = args && args.handler;
      if (eventName && Number.isInteger(handlerId)) {
        const list = eventListeners.get(eventName) || [];
        if (!list.includes(handlerId)) list.push(handlerId);
        eventListeners.set(eventName, list);
      }
      return 1;
    }
    if (cmd === "plugin:event|unlisten") {
      const eventName = args && args.event;
      const handlerId = args && args.handler;
      if (eventName && Number.isInteger(handlerId)) {
        eventListeners.set(eventName, (eventListeners.get(eventName) || []).filter((id) => id !== handlerId));
      }
      return null;
    }
    if (typeof cmd === "string" && cmd.startsWith("plugin:log|")) return null;
    if (cmd === "session_pages") return JSON.parse(JSON.stringify(E2E.pages));
    if (cmd === "human_live_tabs") {
      return E2E.pages.map((page) => ({
        pageId: page.pageId,
        url: page.url,
        title: page.title,
        active: page.state === "ACTIVE",
      }));
    }
    if (cmd === "session_activate_page") {
      E2E.activateTab(args && args.pageId);
      return null;
    }
    if (cmd === "session_close_page") {
      E2E.closeTab(args && args.pageId);
      return null;
    }
    if (cmd === "session_create_page") {
      E2E.addTab({ pageId: "page_2", url: "about:blank", title: "New tab", state: "ACTIVE" });
      return E2E.pages.find((page) => page.pageId === "page_2");
    }
    if (cmd === "automation_execute") {
      const request = (args && args.request) || {};
      const operation = request.operation || request;
      E2E.automation.push(operation);
      const page = E2E.pages.find((item) => item.pageId === operation.pageId);
      const script = String(operation.script || "");
      if (operation.type === "evaluate" && script.includes("events")) {
        const events = E2E.events.splice(0);
        const commands = E2E.commands.splice(0);
        return {
          status: "COMPLETED",
          actionId: "act_drain_e2e",
          data: JSON.stringify({
            events,
            commands,
            visible: true,
            url: page ? page.url : "",
            title: page ? page.title : "",
          }),
          error: null,
        };
      }
      if (operation.type === "evaluate" && script.includes("__keresContainerPickResult || null")) {
        return {
          status: "COMPLETED",
          actionId: "act_container_pick_e2e",
          data: JSON.stringify({
            selector: "ul.feed",
            text: "Feed",
            itemCount: 3,
            itemTag: "li",
            keyAttribute: "data-id",
            sampleKey: "item-1",
            pageUrl: page ? page.url : "https://example.com",
          }),
          error: null,
        };
      }
      if (operation.type === "evaluate" && script.includes("__keresContainerPickActive")) {
        return {
          status: "COMPLETED",
          actionId: "act_container_pick_e2e",
          data: script.includes("__keresContainerPickActive = true") ? "picking" : "stopped",
          error: null,
        };
      }
      return { status: "COMPLETED", actionId: "act_e2e", data: "installed", error: null };
    }
    if (cmd === "human_recording_replay_draft") {
      const steps = (args && args.steps) || [];
      assertIpcSteps(steps, "human_recording_replay_draft");
      E2E.replaySteps = JSON.parse(JSON.stringify(steps));
      return {
        ...JSON.parse(JSON.stringify(FIXTURES.human_recording_replay_draft)),
        total: steps.length,
        completed: steps.length,
      };
    }
    if (cmd === "workflow_save") {
      const workflow = (args && args.workflow) || {};
      assertIpcSteps(workflow.steps, "workflow_save");
      E2E.savedWorkflow = JSON.parse(JSON.stringify(workflow));
      return { ...E2E.savedWorkflow, workflowId: workflow.workflowId || "wf_e2e", revision: 1 };
    }
    if (cmd === "task_attempt_trace") {
      const attemptId = (args && args.attemptId) || "attempt_e2e";
      return {
        executionId: "exec_e2e",
        taskId: args && args.taskId,
        attemptId,
        attemptStatus: "running",
        events: [],
        returned: 0,
        truncated: false,
      };
    }
    if (cmd === "task_create") {
      E2E.taskCreate = JSON.parse(JSON.stringify(args));
      return {
        ...JSON.parse(JSON.stringify(FIXTURES.task_create)),
        executionTarget: "workflow",
        workflowId: E2E.savedWorkflow ? E2E.savedWorkflow.workflowId : "wf_e2e",
      };
    }
    if (Object.prototype.hasOwnProperty.call(FIXTURES, cmd)) {
      const value = FIXTURES[cmd];
      return typeof value === "function" ? value(args) : JSON.parse(JSON.stringify(value));
    }
    console.debug("__GUIDE_UNHANDLED__:" + cmd);
    throw { code: "IPC_UNEXPECTED", category: "IPC", message: "guide stub: no fixture for " + cmd, context: null, recoverable: false };
  }
  window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
  window.__TAURI_INTERNALS__.invoke = invoke;
  window.__TAURI_INTERNALS__.transformCallback = (callback) => {
    const id = nextCallbackId;
    nextCallbackId += 1;
    callbacks.set(id, callback);
    return id;
  };
  window.__TAURI_INTERNALS__.unregisterCallback = (id) => { callbacks.delete(id); };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = window.__TAURI_EVENT_PLUGIN_INTERNALS__ || {};
  window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = () => {};
})();
})();
`;
}
