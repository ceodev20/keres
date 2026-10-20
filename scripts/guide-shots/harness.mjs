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
  developerAccess: { showEndpoints: false },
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
  const trial =
    variant === "trial-spent"
      ? { state: "trial", used: 10, quota: 10 }
      : { state: "trial", used: 3, quota: 10 };
  return {
    // --- app bootstrap -------------------------------------------------
    app_info: {
      name: "Keres",
      version: "0.1.0",
      platform: { os: "windows", arch: "x86_64", family: "windows", runtimeDir: "runtimes" },
    },
    app_health: { status: "ok", version: "0.1.0", startedAtMs: 1790000000000 },
    paths_list: [],
    config_get: CONFIG,
    // --- account --------------------------------------------------------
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
    profile_list: PROFILES,
    // --- workflows --------------------------------------------------------
    agent_list: [],
    task_list: TASKS,
    task_attempts: [],
    task_deliveries: [],
    ai_provider_status: PROVIDERS,
    human_recording_list: [RECORDING],
    human_recording_compiled: null,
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
    // --- koofr ---------------------------------------------------------------
    koofr_status: { connected: true, email: "user@example.com" },
    koofr_list: [
      { name: "backup-1790000000000.kbackup", size: 104857600 },
      { name: "backup-1789913600000.kbackup", size: 103809024 },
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
    variant === "recorder"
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
    if (DRAFT_SEED) window.localStorage.setItem("keres-human-recorder-draft", DRAFT_SEED);
  } catch {}
try {
  Object.defineProperty(window, "matchMedia", {
    value: () => ({ matches: false, media: "", addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} }),
  });
} catch {}
(function () {
  const FIXTURES = ${data};
  const callbacks = new Map();
  let nextCallbackId = 1;
  async function invoke(cmd, args) {
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plugin:event|unlisten") return null;
    if (typeof cmd === "string" && cmd.startsWith("plugin:log|")) return null;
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
`;
}
