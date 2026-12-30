export type ErrorCategory =
  | "CONFIGURATION"
  | "STORAGE"
  | "RUNTIME"
  | "PROCESS"
  | "PROFILE"
  | "ENGINE"
  | "FINGERPRINT"
  | "NETWORK"
  | "SESSION"
  | "AUTOMATION"
  | "MCP"
  | "GATEWAY"
  | "AGENT"
  | "TASK"
  | "ENTERPRISE"
  | "LAB"
  | "UPDATES"
  | "IPC"
  | "PLATFORM"
  | "SECURITY"
  | "INTERNAL";

export interface KeresErrorDto {
  code: string;
  category: ErrorCategory;
  message: string;
  context: string | null;
  recoverable: boolean;
}

export type Theme = "system" | "light" | "dark";
export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";

export interface ApplicationSettings {
  windowTitle: string;
  theme: Theme;
  language: string;
}

export interface RuntimeSettings {
  runtimeDir: string;
}

export interface StorageSettings {
  dataDir: string | null;
  cacheDir: string | null;
  logDir: string | null;
}

export interface LoggingSettings {
  level: LogLevel;
  maxFileSizeBytes: number;
  maxFiles: number;
}

export interface UpdateSettings {
  enabled: boolean;
  channel: string;
  checkOnStartup: boolean;
  /** Custom update-feed URL. Empty = use the built-in default feed
   * (disabling updates is the `enabled` toggle). HTTPS required; loopback
   * HTTP allowed for tests/dev only. */
  feedUrl: string;
}

export type McpAccessPreset = "observe_only" | "browse_and_interact" | "fully_automate";

export interface McpSettings {
  enabled: boolean;
  port: number;
  defaultPreset: McpAccessPreset;
  workflowAuthoring?: boolean;
}

export interface McpStatus {
  enabled: boolean;
  running: boolean;
  port: number | null;
  url: string | null;
  defaultPreset: McpAccessPreset;
  workflowAuthoring?: boolean;
  connections: number;
}

export interface McpUpdates {
  enabled?: boolean;
  port?: number;
  preset?: McpAccessPreset;
  workflowAuthoring?: boolean;
}

/** Automation Gateway settings (Stage 12). Authorization shares the MCP
 * access preset: one user choice governs both local automation interfaces. */
export interface GatewaySettings {
  enabled: boolean;
  port: number;
}

export interface DeveloperAccessSettings {
  /** One persisted switch (ADR-070) that reveals developer surfaces:
   * MCP/AI access, SDK/Playwright gateway, endpoints, Diagnostics. */
  developerMode: boolean;
  /** Disclosure toggle for raw CDP/BiDi connection details. Default off. */
  showEndpoints: boolean;
}

export interface GatewayStatus {
  enabled: boolean;
  running: boolean;
  port: number | null;
  url: string | null;
  /** The endpoint a STOCK Playwright client connects to. */
  playwrightUrl: string | null;
  /** The Playwright version whose protocol Keres speaks. */
  playwrightProtocol: string;
  connections: number;
}

export interface GatewayUpdates {
  enabled?: boolean;
  port?: number;
}

export type AutonomyPreset = "automatic" | "supervised" | "ask_always";

export interface ReportChannel {
  accountId: string;
  toolSlug: string;
  destination: string;
}

export interface AutonomySettings {
  preset: AutonomyPreset;
  notifyOnCompletion: boolean;
  notifyOnFailure: boolean;
  reportChannels: ReportChannel[];
}

export interface AppConfig {
  schemaVersion: number;
  application: ApplicationSettings;
  runtime: RuntimeSettings;
  storage: StorageSettings;
  logging: LoggingSettings;
  update: UpdateSettings;
  mcp: McpSettings;
  gateway: GatewaySettings;
  developerAccess: DeveloperAccessSettings;
  account: AccountSettings;
  autonomy: AutonomySettings;
  integrations: { mode: IntegrationMode };
}

/** Which account server sign-in is verified against. Blank = local-only. */
export interface AccountSettings {
  backendUrl: string;
}

export interface ConfigUpdates {
  theme?: Theme;
  language?: string;
  logLevel?: LogLevel;
  feedUrl?: string;
  updatesEnabled?: boolean;
  checkOnStartup?: boolean;
  autonomyPreset?: AutonomyPreset;
  notifyOnCompletion?: boolean;
  notifyOnFailure?: boolean;
  reportChannels?: ReportChannel[];
}

export interface PlatformInfo {
  os: string;
  arch: string;
  family: string;
  runtimeDir: string;
}

export interface AppInfo {
  name: string;
  version: string;
  platform: PlatformInfo;
}

export interface HealthStatus {
  status: string;
  version: string;
  startedAtMs: number;
}

export interface PathInfo {
  name: string;
  path: string;
  exists: boolean;
}

export type Engine = "chromium" | "gecko" | "camoufox";

export type RuntimeState =
  "CREATED" | "STARTING" | "RUNNING" | "STOPPING" | "STOPPED" | "FAILED" | "CRASHED";

export interface RuntimeEndpoint {
  protocol: string;
  host: string;
  port: number;
  address: string;
}

export interface RuntimeCapabilities {
  automation: boolean;
  screenshots: boolean;
  snapshots: boolean;
  javascript: boolean;
  downloads: boolean;
  networkControl: boolean;
  protocol: string;
}

export interface RuntimeHealth {
  processAlive: boolean;
  endpointAvailable: boolean;
  state: RuntimeState;
  lastCheckAtMs: number | null;
  lastError: string | null;
  uptimeMs: number;
}

export interface RuntimeDescriptor {
  runtimeId: string;
  engine: Engine;
  providerId: string;
  version: string;
  state: RuntimeState;
  processId: number | null;
  endpoint: RuntimeEndpoint | null;
  startedAtMs: number | null;
  /** Wall-clock duration of the most recent successful start (Stage 15). */
  startupDurationMs: number | null;
  createdAtMs: number;
  capabilities: RuntimeCapabilities;
  health: RuntimeHealth;
  profileId: string | null;
}

/** Aggregated metrics snapshot (Stage 15). Aggregates only, never sensitive. */
export interface MetricsAggregate {
  key: string;
  count: number;
  minMs: number;
  maxMs: number;
  lastMs: number;
}

export interface SerializedLaunch {
  engine: string;
  source: string;
  resolveMs: number;
  prepareMs: number;
  spawnAndReadinessMs: number;
  totalMs: number;
}

export interface SecurityCounters {
  mcpAuthFailures: number;
  gatewayAuthFailures: number;
  permissionDenials: number;
}

/** Cumulative agent-execution counters (Stage 20; memory 21; approvals 22). Counts and token sums only. */
export interface AgentCounters {
  started: number;
  completed: number;
  partialSuccess: number;
  failed: number;
  cancelled: number;
  timedOut: number;
  limitReached: number;
  modelCalls: number;
  toolCalls: number;
  retries: number;
  inputTokens: number;
  outputTokens: number;
  memoryWrites: number;
  memoryReads: number;
  memoryDeletes: number;
  memoryDenied: number;
  historySummaries: number;
  approvalsRequested: number;
  approvalsGranted: number;
  approvalsDenied: number;
  approvalsExpired: number;
  pauses: number;
  emergencyStops: number;
}

export interface MetricsSnapshot {
  launches: MetricsAggregate[];
  launchDetail: SerializedLaunch[];
  starts: MetricsAggregate[];
  operations: MetricsAggregate[];
  healthPass: MetricsAggregate | null;
  security: SecurityCounters;
  agents: AgentCounters;
  collectedAtMs: number;
}

export interface CreateRuntimeRequest {
  engine: Engine;
  profileId?: string | null;
  headless: boolean;
  startupUrl?: string | null;
}

export interface RuntimeEventPayload {
  type:
    | "RUNTIME_CREATED"
    | "RUNTIME_STARTING"
    | "RUNTIME_STARTED"
    | "RUNTIME_STOPPING"
    | "RUNTIME_STOPPED"
    | "RUNTIME_CRASHED"
    | "RUNTIME_FAILED"
    | "RUNTIME_RESTARTED"
    | "RUNTIME_RECOVERED";
  runtimeId: string;
  [key: string]: unknown;
}

export type EngineSource = "managed" | "system" | "env" | "none";

export type SessionState =
  | "CREATED"
  | "STARTING"
  | "READY"
  | "ACTIVE"
  | "IDLE"
  | "CLOSING"
  | "CLOSED"
  | "FAILED"
  | "INTERRUPTED"
  | "RECOVERING";

export type SessionOwner =
  | { type: "user"; id: string | null }
  | { type: "agent"; id: string }
  | { type: "task"; id: string }
  | { type: "system" }
  | { type: "apiClient"; id: string };

export interface SessionPermissions {
  sessionRead: boolean;
  sessionControl: boolean;
  pageList: boolean;
  pageCreate: boolean;
  pageClose: boolean;
  automationNavigate: boolean;
  automationInput: boolean;
  automationScreenshot: boolean;
  automationSnapshot: boolean;
  automationEvaluate: boolean;
  automationCookies: boolean;
  automationStorage: boolean;
  automationDownloads: boolean;
  automationNetworkObserve: boolean;
  automationNetworkBody: boolean;
}

export interface SessionCapabilities {
  engine: Engine;
  protocol: string;
  pageOps: boolean;
  navigationEvents: boolean;
  webdriverDisclosure: boolean;
  webdriverValue: boolean;
}

export interface SessionDescriptor {
  sessionId: string;
  runtimeId: string;
  profileId: string | null;
  engine: Engine;
  state: SessionState;
  owner: SessionOwner;
  capabilities: SessionCapabilities;
  pageCount: number;
  createdAtMs: number;
  startedAtMs: number | null;
  lastActivityAtMs: number;
}

export interface CreateSessionRequest {
  runtimeId: string;
  owner: SessionOwner;
}

export type PageState =
  "CREATED" | "LOADING" | "READY" | "ACTIVE" | "CLOSING" | "CLOSED" | "FAILED";

export interface PageModel {
  pageId: string;
  sessionId: string;
  nativeId: string;
  url: string;
  title: string;
  state: PageState;
  createdAtMs: number;
}

export type SessionEventType =
  | "SESSION_CREATED"
  | "SESSION_READY"
  | "SESSION_ACTIVE"
  | "SESSION_IDLE"
  | "SESSION_INTERRUPTED"
  | "SESSION_RECOVERING"
  | "SESSION_RECOVERED"
  | "SESSION_FAILED"
  | "SESSION_CLOSING"
  | "SESSION_CLOSED"
  | "PAGE_CREATED"
  | "PAGE_CLOSED"
  | "PAGE_UPDATED"
  | "PAGE_CRASHED"
  | "BROWSER_EVENT";

export interface SessionEventPayload {
  type: SessionEventType;
  sessionId: string;
  [key: string]: unknown;
}

export interface ChromiumCandidate {
  id: string;
  label: string;
  version: string;
  executable: string;
  source: string;
  recommended: boolean;
}

export interface EngineStatus {
  engine: Engine;
  provider: string;
  source: EngineSource;
  version: string | null;
  executable: string | null;
}

export interface EngineInstallResult {
  version: string;
  executable: string;
  downloadedBytes: number;
}

export type EngineInstallStage =
  "preparing" | "downloading" | "verifying" | "extracting" | "finishing" | "paused" | "installed";

export interface EngineInstallProgress {
  engine: Engine;
  stage: EngineInstallStage;
  message: string;
  version: string | null;
  downloadedBytes: number;
  totalBytes: number | null;
  resumedFromBytes: number;
}

export interface EnginePartialDownload {
  version: string;
  downloadedBytes: number;
  totalBytes: number | null;
}

export type CapabilitySupport = "supported" | "unsupported" | "partial" | "versionDependent";

export interface CapabilityReport {
  name: string;
  support: CapabilitySupport;
  note: string | null;
}

export interface EngineCapabilities {
  capabilities: CapabilityReport[];
}

export interface CompatibilityIssue {
  kind: string;
  message: string;
}

export interface CompatibilityReport {
  compatible: boolean;
  engine: Engine;
  requiredVersion: string | null;
  actualVersion: string | null;
  issues: CompatibilityIssue[];
}

export interface EngineDescriptor {
  engine: Engine;
  provider: string;
  source: EngineSource;
  version: string | null;
  executable: string | null;
  available: boolean;
  protocol: string;
  capabilities: EngineCapabilities;
  compatibility: CompatibilityReport;
  platform: string;
  architecture: string;
  download?: EnginePartialDownload | null;
}

export interface EngineDiagnostics {
  engine: Engine;
  provider: string;
  source: string;
  version: string | null;
  executable: string | null;
  platform: string;
  architecture: string;
  protocol: string;
  capabilities: EngineCapabilities;
  compatibility: CompatibilityReport;
  generatedAtMs: number;
}

export interface Page {
  id: string;
  url: string;
  title: string;
  context: string | null;
}

/** Normalized protocol-level status snapshot returned by the status commands. */
export interface ProtocolStatus {
  engine: Engine;
  protocol: string;
  version: string;
  userAgent: string;
  pages: Page[];
}

export interface BrowserVersion {
  protocolVersion: string;
  product: string;
  revision: string;
  userAgent: string;
  jsVersion: string;
}

export interface BidiContext {
  id: string;
  url: string;
  title: string;
  userContext: string | null;
}

export interface BidiStatus {
  sessionId: string;
  browserName: string;
  browserVersion: string;
  userAgent: string;
  contexts: BidiContext[];
}

export type ProfileEngine = "automatic" | "chromium" | "gecko" | "camoufox";

export type ProfileEnvironment = "standard" | "private" | "automation" | "developer" | "custom";

export type NetworkMode = "direct" | "proxy";

export type ProxyProtocol = "http" | "https" | "socks5";

export type DnsMode = "automatic";

export type ProxyAuth = { type: "none" } | { type: "credentials"; credentialId: string };

export interface ProxyConfig {
  protocol: ProxyProtocol;
  host: string;
  port: number;
  auth: ProxyAuth;
}

export interface ProfileNetwork {
  mode: NetworkMode;
  proxy: ProxyConfig | null;
  dnsMode: DnsMode;
}

/** Live per-profile network state (mirrors the Rust `NetworkState` enum). */
export type NetworkState =
  "UNKNOWN" | "CHECKING" | "CONNECTED" | "DEGRADED" | "DISCONNECTED" | "ERROR";

/** IPC-safe snapshot of a profile's network status. Never contains credentials. */
export interface NetworkStatus {
  profileId: string;
  state: NetworkState;
  connection: string | null;
  latencyMs: number | null;
  lastCheckedAtMs: number | null;
  error: string | null;
}

/** Result of a user-initiated network test. `detail` is plain-language and safe to show. */
export interface NetworkTestResult {
  profileId: string;
  ok: boolean;
  state: NetworkState;
  latencyMs: number;
  checkedAtMs: number;
  detail: string;
  errorCode: string | null;
}

export interface CredentialSetRequest {
  username: string;
  password: string;
}

export interface CredentialSetResponse {
  credentialId: string;
}

export type NetworkEventPayload =
  | { type: "NETWORK_CONFIGURED"; profileId: string }
  | { type: "NETWORK_TEST_STARTED"; profileId: string }
  | {
      type: "NETWORK_TEST_COMPLETED";
      profileId: string;
      state: NetworkState;
      latencyMs: number | null;
    }
  | { type: "NETWORK_STATE_CHANGED"; profileId: string; state: NetworkState };

export type ProfileState = "STOPPED" | "STARTING" | "RUNNING" | "STOPPING" | "CRASHED" | "ERROR";

export interface ProfileDescriptor {
  id: string;
  name: string;
  engine: ProfileEngine;
  environment: ProfileEnvironment;
  network: ProfileNetwork;
  startupUrl: string | null;
  headless: boolean;
  /** Opt-in relaunch after a runtime crash (Stage 15). Default false. */
  autoRestart: boolean;
  chromiumBrowser?: string;
  status: ProfileState;
  runtimeId: string | null;
  error: string | null;
  dataDir: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface CreateProfileRequest {
  name: string;
  engine?: ProfileEngine;
  environment?: ProfileEnvironment;
  /** Pinned browser OS signals (host/windows/linux/macos/android/ios). */
  appearance?: string;
  /** Device class (desktop/laptop/tablet/mobile). */
  device?: string;
  network?: ProfileNetwork;
  startupUrl?: string;
  headless?: boolean;
  autoRestart?: boolean;
  chromiumBrowser?: string;
}

export interface UpdateProfileRequest {
  name?: string;
  engine?: ProfileEngine;
  environment?: ProfileEnvironment;
  network?: ProfileNetwork;
  startupUrl?: string;
  clearStartupUrl?: boolean;
  headless?: boolean;
  autoRestart?: boolean;
  chromiumBrowser?: string;
}

export interface ProfileEventPayload {
  type:
    | "PROFILE_CREATED"
    | "PROFILE_UPDATED"
    | "PROFILE_DELETED"
    | "PROFILE_LAUNCHED"
    | "PROFILE_STOPPED"
    | "PROFILE_LOCKED"
    | "PROFILE_UNLOCKED"
    | "PROFILE_AUTO_RESTART_EXHAUSTED";
  profileId: string;
  [key: string]: unknown;
}

export type CanvasPolicy = "native" | "seededNoise" | "disabled";

export interface EnvironmentBrowserIdentity {
  family: string;
  version: string;
  userAgent: string | null;
}

export type ProfileDevice = "desktop" | "laptop" | "tablet" | "mobile";

export type PinnedOs = "host" | "windows" | "linux" | "macos" | "android" | "ios";

export interface EnvironmentOperatingSystem {
  /** Pinned OS choice (absent on fixtures predating Stage 30). */
  targetOs?: string;
  platform: string;
  architecture: string;
  deviceClass: string;
}

export interface EnvironmentDisplay {
  width: number;
  height: number;
  availableWidth: number;
  availableHeight: number;
  devicePixelRatio: number;
  colorDepth: number;
}

export interface EnvironmentLocale {
  language: string;
  preferences: string[];
}

export interface EnvironmentHardware {
  logicalCores: number;
  memoryClass: string;
}

export interface EnvironmentBehavior {
  navigatorWebdriver: boolean;
}

/** IPC-safe view of a profile's environment (no seed). */
export interface EnvironmentDescriptor {
  profileId: string;
  environmentId: string;
  preset: ProfileEnvironment;
  generatorVersion: number;
  browser: EnvironmentBrowserIdentity;
  os: EnvironmentOperatingSystem;
  display: EnvironmentDisplay;
  locale: EnvironmentLocale;
  timezone: string;
  hardware: EnvironmentHardware;
  canvas: CanvasPolicy;
  behavior: EnvironmentBehavior;
  createdAtMs: number;
  updatedAtMs: number;
}

export type AuditStatus = "consistent" | "warning" | "unsupported" | "unknown";

export interface AuditCheck {
  name: string;
  status: AuditStatus;
  detail: string | null;
}

export interface EnvironmentAudit {
  profileId: string;
  environmentId: string;
  generatedAtMs: number;
  checks: AuditCheck[];
}

export type IssueSeverity = "error" | "warning";

export interface ValidationIssue {
  severity: IssueSeverity;
  code: string;
  message: string;
}

export interface ValidationReport {
  valid: boolean;
  issues: ValidationIssue[];
}

export interface EnvironmentUpdateRequest {
  localeLanguage?: string;
  localePreferences?: string[];
  timezone?: string;
  display?: {
    width?: number;
    height?: number;
    devicePixelRatio?: number;
  };
  canvas?: CanvasPolicy;
  navigatorWebdriver?: boolean;
}

// --- Stage 10: Automation API ---------------------------------------------

export type AutomationSupport = "supported" | "unsupported";

export interface AutomationCapabilityReport {
  name: string;
  support: AutomationSupport;
  note: string | null;
}

export interface AutomationCapabilities {
  engine: Engine;
  protocol: string;
  capabilities: AutomationCapabilityReport[];
}

export type Locator =
  | { type: "css"; selector: string }
  | { type: "xpath"; expression: string }
  | { type: "text"; text: string; exact: boolean }
  | { type: "role"; role: string; name: string | null }
  | { type: "label"; text: string }
  | { type: "placeholder"; text: string }
  | { type: "testId"; id: string };

export type ElementTarget =
  | { type: "locator"; locator: Locator }
  | { type: "ref"; refId: string }
  | { type: "frame"; frame: Locator; locator: Locator };

export type NavigationWaitUntil = "COMMIT" | "DOM_CONTENT_LOADED" | "LOAD" | "network_idle";

export type ActionStatus = "COMPLETED" | "FAILED" | "CANCELLED" | "TIMEOUT";

export interface ActionResult {
  actionId: string;
  status: ActionStatus;
  durationMs: number;
  data: unknown | null;
  error: KeresErrorDto | null;
}

export interface SnapshotLimits {
  maxElements: number;
  maxTextLength: number;
  interactiveOnly: boolean;
  visibleOnly: boolean;
}

export interface ElementStates {
  visible: boolean;
  enabled: boolean;
  checked: boolean;
  editable: boolean;
}

export interface SnapshotElement {
  refId: string;
  tag: string;
  role: string | null;
  name: string | null;
  text: string | null;
  value: string | null;
  states: ElementStates;
  attributes: Record<string, string>;
  selector: string | null;
  children: SnapshotElement[];
}

export interface PageSnapshot {
  pageId: string;
  url: string;
  title: string;
  elements: SnapshotElement[];
  truncated: boolean;
}

export type ScreenshotFormat = "PNG" | "JPEG";
export type ScreenshotMode = "VIEWPORT" | "FULL_PAGE" | "ELEMENT";

export interface ScreenshotOptions {
  mode: ScreenshotMode;
  format: ScreenshotFormat;
  quality: number | null;
  fullPage: boolean;
}

export interface ScreenshotData {
  format: ScreenshotFormat;
  mime: string;
  base64: string;
  width: number;
  height: number;
}

export interface CookieModel {
  name: string;
  value: string;
  domain: string;
  path: string;
  secure: boolean;
  httpOnly: boolean;
  sameSite: string | null;
  expiresMs: number | null;
}

export type StorageType = "LOCAL" | "SESSION";

export interface StorageEntry {
  key: string;
  value: string;
}

export interface FrameInfo {
  frameId: string;
  parentId: string | null;
  url: string;
  name: string | null;
}

export type DialogKind = "ALERT" | "CONFIRM" | "PROMPT" | "BEFORE_UNLOAD" | "OTHER";

export interface DialogInfo {
  pageId: string;
  kind: DialogKind;
  message: string;
  defaultValue: string | null;
}

export type DownloadState = "IN_PROGRESS" | "COMPLETED" | "FAILED" | "CANCELLED";

export interface DownloadHandle {
  id: string;
  url: string;
  filename: string;
  mime: string | null;
  state: DownloadState;
  sizeBytes: number | null;
}

export interface NetworkRequestSummary {
  requestId: string;
  url: string;
  method: string;
  resourceType: string | null;
  status: number | null;
  startedAtMs: number;
  completedAtMs: number | null;
  failed: boolean;
}

export type WaitForSelectorState = "VISIBLE" | "HIDDEN" | "ATTACHED" | "DETACHED";
export type LoadState = "DOM_CONTENT_LOADED" | "LOAD" | "NETWORK_IDLE";

export type UrlPattern =
  | { type: "exact"; value: string }
  | { type: "glob"; value: string }
  | { type: "contains"; value: string };

export interface BatchAction {
  actionId: string | null;
  operation: AutomationOperation;
}

export interface BatchResult {
  completed: number;
  failed: boolean;
  remaining: number;
  results: ActionResult[];
}

export interface AutomationRequest {
  sessionId: string;
  actionId: string | null;
  operation: AutomationOperation;
}

export type AutomationOperation =
  | { type: "navigate"; pageId: string; url: string; waitUntil?: NavigationWaitUntil }
  | { type: "reload"; pageId: string }
  | { type: "back"; pageId: string }
  | { type: "forward"; pageId: string }
  | { type: "click"; pageId: string; target: ElementTarget; clickCount?: number }
  | { type: "doubleClick"; pageId: string; target: ElementTarget }
  | { type: "fill"; pageId: string; target: ElementTarget; value: string }
  | { type: "type"; pageId: string; target: ElementTarget; text: string }
  | { type: "press"; pageId: string; target: ElementTarget; key: string }
  | { type: "selectOption"; pageId: string; target: ElementTarget; values: string[] }
  | { type: "check"; pageId: string; target: ElementTarget }
  | { type: "uncheck"; pageId: string; target: ElementTarget }
  | { type: "hover"; pageId: string; target: ElementTarget }
  | { type: "focus"; pageId: string; target: ElementTarget }
  | { type: "blur"; pageId: string; target: ElementTarget }
  | { type: "scroll"; pageId: string; x: number; y: number }
  | { type: "scrollIntoView"; pageId: string; target: ElementTarget }
  | { type: "keyDown"; pageId: string; key: string }
  | { type: "keyUp"; pageId: string; key: string }
  | { type: "insertText"; pageId: string; text: string }
  | { type: "mouseMove"; pageId: string; x: number; y: number }
  | { type: "mouseClick"; pageId: string; x: number; y: number; clickCount: number }
  | { type: "mouseDown"; pageId: string }
  | { type: "mouseUp"; pageId: string }
  | { type: "wheel"; pageId: string; deltaX: number; deltaY: number }
  | {
      type: "waitForSelector";
      pageId: string;
      locator: Locator;
      state: WaitForSelectorState;
      timeoutMs?: number;
    }
  | { type: "waitForUrl"; pageId: string; pattern: UrlPattern; timeoutMs?: number }
  | { type: "waitForLoadState"; pageId: string; state: LoadState; timeoutMs?: number }
  | { type: "waitForFunction"; pageId: string; script: string; timeoutMs?: number }
  | { type: "waitForTimeout"; pageId: string; ms: number }
  | { type: "evaluate"; pageId: string; script: string }
  | { type: "snapshot"; pageId: string; limits?: SnapshotLimits }
  | { type: "screenshot"; pageId: string; options: ScreenshotOptions }
  | {
      type: "screenshotElement";
      pageId: string;
      target: ElementTarget;
      format: ScreenshotFormat;
      quality?: number;
    }
  | { type: "getText"; pageId: string; target: ElementTarget }
  | { type: "getAttribute"; pageId: string; target: ElementTarget; name: string }
  | { type: "getProperty"; pageId: string; target: ElementTarget; name: string }
  | { type: "getHtml"; pageId: string; target: ElementTarget }
  | { type: "isVisible"; pageId: string; target: ElementTarget }
  | { type: "isEnabled"; pageId: string; target: ElementTarget }
  | { type: "isChecked"; pageId: string; target: ElementTarget }
  | { type: "isEditable"; pageId: string; target: ElementTarget }
  | { type: "getCookies"; pageId: string }
  | { type: "setCookie"; pageId: string; cookie: CookieModel }
  | { type: "deleteCookie"; pageId: string; name: string; url: string }
  | { type: "clearCookies"; pageId: string }
  | { type: "getStorage"; pageId: string; storageType: StorageType }
  | { type: "setStorage"; pageId: string; storageType: StorageType; key: string; value: string }
  | { type: "removeStorage"; pageId: string; storageType: StorageType; key: string }
  | { type: "clearStorage"; pageId: string; storageType: StorageType }
  | { type: "listFrames"; pageId: string }
  | { type: "dialogAccept"; pageId: string }
  | { type: "dialogDismiss"; pageId: string }
  | { type: "dialogInput"; pageId: string; text: string }
  | { type: "listDownloads" }
  | { type: "setInputFiles"; pageId: string; target: ElementTarget; files: string[] }
  | { type: "listNetworkRequests"; pageId: string }
  | { type: "batch"; actions: BatchAction[] };

export type AutomationEventPayload = {
  type:
    | "ACTION_STARTED"
    | "ACTION_COMPLETED"
    | "ACTION_FAILED"
    | "ACTION_CANCELLED"
    | "NAVIGATION_STARTED"
    | "NAVIGATION_COMPLETED"
    | "NAVIGATION_FAILED"
    | "DIALOG_OPENED"
    | "DIALOG_CLOSED"
    | "CONSOLE_MESSAGE"
    | "PAGE_ERROR"
    | "DOWNLOAD_STARTED"
    | "DOWNLOAD_FINISHED"
    | "NETWORK_REQUEST"
    | "NETWORK_RESPONSE"
    | "PERMISSION_DENIED";
  sessionId: string;
  [key: string]: unknown;
};

// ---- Updates (Stage 17) ----

export interface UpdateInfo {
  currentVersion: string;
  availableVersion: string;
  notes: string | null;
  artifactUrl: string;
  artifactSignature: string;
  artifactSha256: string | null;
}

export type UpdateCheckOutcome =
  { kind: "upToDate"; currentVersion: string } | { kind: "available"; info: UpdateInfo };

export interface CachedCheck {
  checkedAtMs: number;
  outcome: UpdateCheckOutcome;
}

export interface UpdatesStatus {
  currentVersion: string;
  channel: string;
  enabled: boolean;
  checkOnStartup: boolean;
  feedUrlConfigured: boolean;
  usesDefaultFeed: boolean;
  lastCheck: CachedCheck | null;
}

export interface UpdateInstallResult {
  launchedInstaller: boolean;
  stagedPath: string;
}

// ---- Engine updates (Stage 17) ----

export interface EngineUpdateInfo {
  engine: Engine;
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
}

// ---- Enterprise Foundation (Stage 18) ----

export type EnterpriseMode = "personal" | "organization";

export interface EnterpriseStatus {
  mode: EnterpriseMode;
  organizationId: string;
  organizationName: string;
  workspaceCount: number;
  memberCount: number;
  teamCount: number;
  managedResourceCount: number;
}

export type AuditResult = "allowed" | "denied" | "failed";

export interface AuditEvent {
  eventId: string;
  timestampMs: number;
  organizationId: string;
  workspaceId: string | null;
  actorId: string;
  resourceType: string | null;
  resourceId: string | null;
  action: string;
  result: AuditResult;
  requestId: string | null;
  metadata: Record<string, unknown>;
}

export interface AuditQuery {
  resourceType?: string | null;
  actionPrefix?: string | null;
  result?: AuditResult | null;
  limit?: number | null;
  offset?: number;
}

export interface AuditPage {
  events: AuditEvent[];
  skippedMalformed: number;
  hasMore: boolean;
}

// --- Agents (Stage 19) -------------------------------------------------------

export type AgentProviderKind =
  | "mock"
  | "openai_compatible"
  | "anthropic"
  | "google"
  | "openai"
  | "openrouter"
  | "xai"
  | "groq"
  | "deepseek"
  | "mistral"
  | "together"
  | "fireworks"
  | "ollama_cloud"
  | "opencode_go"
  | "managed"
  | "ollama_local"
  | "lm_studio"
  | "vllm"
  | "keres_local";

export type ExecutionStatus =
  "completed" | "partial_success" | "failed" | "cancelled" | "limit_reached" | "timed_out";

export type StepStatus = "completed" | "failed" | "denied";

/** Observation detail level chosen on the agent definition (Stage 20 §7). */
export type ObservationLevel = "standard" | "minimal";

// --- Agent memory (Stage 21, ADR-021) -----------------------------------------

export type MemoryKind = "preference" | "fact" | "procedure" | "episode";

export type MemorySource = "user" | "agent" | "system";

export type MemoryConfidence = "explicit" | "inferred";

export type MemoryImportance = "low" | "normal" | "high" | "critical";

export type RetentionPreset = "days_30" | "days_90" | "permanent";

export interface MemoryPolicy {
  enabled: boolean;
  retention: RetentionPreset;
}

/** One persisted long-term memory item (inspection-safe metadata + content). */
export interface MemoryItem {
  id: string;
  agentId: string;
  kind: MemoryKind;
  content: string;
  source: MemorySource;
  confidence: MemoryConfidence;
  importance: MemoryImportance;
  createdAtMs: number;
  updatedAtMs: number;
  lastAccessedAtMs: number;
  expiresAtMs?: number;
  version: number;
}

export type FailureCategory =
  | "validation_error"
  | "permission_denied"
  | "profile_unavailable"
  | "browser_error"
  | "model_error"
  | "network_error"
  | "cancelled";

export interface AgentLimits {
  maxSteps: number;
  maxToolCalls: number;
  maxRuntimeMs: number;
  /** Shared retry budget for provider transport failures + session reconnects. */
  maxRetries: number;
  retryDelayMs: number;
}

export interface AgentSummary {
  id: string;
  name: string;
  description: string;
  profileId: string;
  providerId: AgentProviderKind;
  model: string;
  permissionPreset: McpAccessPreset;
  approvalPolicy: ApprovalPolicy;
  createdAtMs: number;
  updatedAtMs: number;
}

// --- Stage 22: permissions & human-in-the-loop (ADR-022) ----------------------

export type ApprovalPreset = "safe" | "balanced" | "autonomous";

export type PermissionDecision = "allow" | "ask" | "deny";

export type ActionClass =
  "observe" | "navigate" | "interact" | "script" | "file" | "clipboard" | "os_input";

export type ApprovalRiskLevel = "low" | "medium" | "high" | "critical";

/** Per-class overrides (advanced). Absent keys inherit the preset base. */
export interface ClassOverrides {
  observe?: PermissionDecision;
  navigate?: PermissionDecision;
  interact?: PermissionDecision;
  script?: PermissionDecision;
  file?: PermissionDecision;
  clipboard?: PermissionDecision;
  os_input?: PermissionDecision;
}

/** Navigation host rules; blocked always wins, non-empty allowed denies the rest. */
export interface DomainRules {
  allowed: string[];
  blocked: string[];
}

export interface ApprovalPolicy {
  preset: ApprovalPreset;
  overrides?: ClassOverrides;
  domains?: DomainRules;
}

/** One pending approval request. `preview` is the ONLY payload text surfaced
 * (size-capped + secret-screened); never page dumps or credentials. */
export interface ApprovalRequest {
  id: string;
  executionId: string;
  agentId: string;
  profileId: string;
  tool: string;
  actionClass: string;
  risk: ApprovalRiskLevel;
  reason: string;
  preview: string | null;
  actionHash: string;
  createdAtMs: number;
  expiresAtMs: number;
}

export type AgentDefinition = AgentSummary & {
  limits: AgentLimits;
  observationLevel: ObservationLevel;
  memoryPolicy: MemoryPolicy;
};

export interface AgentCreateRequest {
  name: string;
  description?: string;
  profileId: string;
  providerId: AgentProviderKind;
  model: string;
  permissionPreset: McpAccessPreset;
  approvalPolicy?: ApprovalPolicy;
  observationLevel?: ObservationLevel;
  limits?: AgentLimits;
  memoryPolicy?: MemoryPolicy;
}

export interface ExecutionDescriptor {
  executionId: string;
  agentId: string;
  status: string;
  /** Live state-machine phase: initializing | running | waiting_for_model | executing_tool | processing_result | recovering. */
  phase: string;
}

export interface StepRecord {
  seq: number;
  tool: string;
  status: StepStatus;
  errorCode: string | null;
  durationMs: number;
}

export interface FailureInfo {
  category: FailureCategory;
  code: string | null;
  message: string;
}

/** Provider-billed tokens for one run, summed from provider-reported figures. */
export interface ModelUsage {
  inputTokens: number;
  outputTokens: number;
  modelCalls: number;
  unmeasuredCalls: number;
}

/** Usage attributed to one (provider, model) pair. */
export interface UsageSlice {
  provider: string;
  model: string;
  usage: ModelUsage;
}

export interface ExecutionRecord {
  executionId: string;
  agentId: string;
  agentName: string;
  goal: string;
  status: ExecutionStatus;
  startedAtMs: number;
  finishedAtMs: number;
  steps: StepRecord[];
  resultSummary: string | null;
  failure: FailureInfo | null;
  limitHit: string | null;
  /** Provider-billed totals (zero for pre-tracking runs and free replays). */
  usage: ModelUsage;
  model: string;
  provider: string;
  /** Billed micro-dollars at finish-time list prices; null = no known price. */
  costMicroUsd?: number | null;
  costExact: boolean;
}

// --- Human interactive recordings ----------------------------------------

export type HumanStepKind =
  | "navigate"
  | "click"
  | "doubleClick"
  | "fill"
  | "type"
  | "press"
  | "select"
  | "scroll"
  | "hover"
  | "extract"
  | "wait"
  | "if"
  | "tabOpen"
  | "tabSwitch"
  | "tabClose"
  | "clipboardCopy"
  | "clipboardPaste"
  | "upload"
  | "screenshot"
  | "ai"
  | "app"
  | "read"
  | "write"
  | "delete"
  | "setVariable"
  | "restart"
  | "loop"
  | "loopEnd"
  | "transform"
  | "script"
  | "runRecording"
  | "notify"
  | "http";

export type ConditionSource =
  "element" | "variable" | "clipboard" | "pageUrl" | "pageTitle" | "constant";
export type ConditionOperator =
  | "contains"
  | "equals"
  | "notContains"
  | "notEquals"
  | "exists"
  | "notExists"
  | "visible"
  | "hidden";

export interface HumanCondition {
  frameSelector?: string | null;
  source: ConditionSource;
  selector?: string | null;
  locator?: Locator | null;
  attribute?: string | null;
  operator: ConditionOperator;
  expected: string;
  timeoutMs: number;
  elseAction?: string | null;
  thenDo?: string | null;
}

/** What a step does when its target can't be found at replay time. Shown in
 * the UI as plain language ("If this step gets stuck…"). */
export type OnStuck = "auto" | "noAi" | "stop";

export interface StepResilience {
  onStuck?: OnStuck;
  skipIfMissing?: boolean;
  settleBeforeMs?: number;
}

export type DynamicMatchMode = "attribute" | "text" | "contains";

/** Resolve a click from the item that triggered a live watch. */
export interface AlertStep {
  title: string;
  message: string;
  remote: boolean;
  channels: DeliveryChannel[];
  stopOnFailure: boolean;
}

export interface DynamicTarget {
  containerSelector: string;
  itemSelector?: string | null;
  keyAttribute: string;
  value: string;
  actionSelector?: string | null;
  matchMode: DynamicMatchMode;
}

export interface HumanStep {
  seq: number;
  kind: HumanStepKind;
  label?: string | null;
  selector?: string | null;
  locator?: Locator | null;
  tag?: string | null;
  role?: string | null;
  name?: string | null;
  text?: string | null;
  value?: string | null;
  url?: string | null;
  variable?: string | null;
  attribute?: string | null;
  key?: string | null;
  condition?: HumanCondition | null;
  resilience?: StepResilience | null;
  pageUrl?: string | null;
  /** Top-document CSS of the iframe holding the target (frame-aware picker). */
  frameSelector?: string | null;
  meta: Record<string, string>;
  /** Anonymous-tool spec for Transform steps (promoted cached cleanups). */
  transform?: ValueTransform | null;
  /** Rhai recipe spec for Script steps (AI-authored, verified at authoring). */
  script?: ScriptSpec | null;
  /** Sub-flow spec for Run-another-recording steps (explicit composition). */
  runRecording?: RunRecordingSpec | null;
  /** Resolve this step's target from the item that triggered a live watch. */
  dynamic?: DynamicTarget | null;
  /** Alert config for `notify` steps. */
  alert?: AlertStep | null;
}

/** Cached anonymous tool: pure recomputation of a model-composed value. */
export interface ValueTransform {
  op: string;
  args: string[];
}

/** AI-authored Rhai recipe over fixed Rust primitives (zero-token replay). */
export interface ScriptSpec {
  source: string;
  version?: number;
  verifiedOutputHash?: string | null;
  batch?: ScriptBatchSpec | null;
}

export interface ScriptBatchSpec {
  filePath: string;
  format?: string;
  rowVar?: string;
  columnMap?: Record<string, string>;
  limit?: number | null;
  outputPath?: string | null;
}

/** Explicit sub-flow call: run another saved recording inline (cycle-guarded). */
export interface RunRecordingSpec {
  recordingId: string;
  recordingName: string;
}

/** Authoring-gate result for a Script-step candidate. */
export interface ScriptVerifyResult {
  ok: boolean;
  output?: string | null;
  hash?: string | null;
  error?: string | null;
  errorCode?: string | null;
}

/** Plain-English generation outcome for a Script-step draft. */
export interface ScriptGenerateResult {
  source: string;
  syntaxOk: boolean;
  syntaxError?: string | null;
  providerUsed?: string | null;
  error?: string | null;
  /** True when a draft parsed AND ran cleanly against the live variables —
   * the editor can mark it verified immediately (one-click Generate). */
  verified?: boolean;
  output?: string | null;
  hash?: string | null;
  attempts?: number;
}

export interface HumanRecording {
  schemaVersion: number;
  recordingId: string;
  name: string;
  profileId: string;
  engine: string | null;
  status: string;
  createdAtMs: number;
  updatedAtMs: number;
  durationMs: number;
  steps: HumanStep[];
  /** Cap on scoped AI fixes per replay. Absent = default (5); 0 = no AI repairs. */
  aiFixBudget?: number | null;
  /** Fidelity notes from capture pipelines (e.g. MCP auto-record): state-changing ops with no replayable form. Non-empty means replay may diverge where listed ops mattered. */
  warnings?: string[];
}

// --- Canonical workflows (ADR-074) ---------------------------------------

export type WorkflowSourceKind = "human" | "agent" | "template" | "import";

export interface WorkflowSource {
  kind: WorkflowSourceKind;
  /** The hrec_* / rec_* id this workflow was migrated from, when any. */
  legacyRecordingId?: string | null;
  agentId?: string | null;
  sourceExecutionId?: string | null;
}

export interface WorkflowVariable {
  name: string;
  description?: string;
  secret?: boolean;
}

export interface WorkflowSettings {
  aiFixBudget?: number | null;
}

export interface WorkflowRequirements {
  engine?: string | null;
}

/** The authoritative authoring artifact: what a task does. */
export interface WorkflowDefinition {
  schemaVersion: number;
  workflowId: string;
  revision: number;
  name: string;
  goal: string;
  source: WorkflowSource;
  /** Existing recorder step JSON; native, condition, Smart (Rhai), and AI. */
  steps: HumanStep[];
  variables?: WorkflowVariable[];
  settings?: WorkflowSettings;
  requirements?: WorkflowRequirements;
  defaultProfileId?: string | null;
  warnings?: string[];
  createdAtMs: number;
  updatedAtMs: number;
}

export interface WorkflowPlanVariable {
  name: string;
  description?: string;
  secret?: boolean;
}

export interface WorkflowReconPage {
  url: string;
  title: string;
  evidence: string;
  screenshot?: ScreenshotData | null;
  error?: string | null;
}

export interface WorkflowPlanApp {
  toolkit: string;
  name: string;
  actions: string[];
  connected: boolean;
  setup: string[];
}

export interface WorkflowPlan {
  schemaVersion: number;
  knowledgeVersion: number;
  goal: string;
  rules: string[];
  steps: string[];
  expectedOutput?: string | null;
  variables: WorkflowPlanVariable[];
  workflow: WorkflowDefinition;
  warnings: string[];
  model: string;
  provider: string;
  managed: boolean;
  visionUsed: boolean;
  target: "browser" | "apps" | "mixed" | "auto";
  apps: WorkflowPlanApp[];
  recon: WorkflowReconPage[];
}

export interface WorkflowMigrationFailure {
  source: string;
  id: string;
  error: string;
}

export interface WorkflowMigrationReport {
  dryRun: boolean;
  humanCreated: number;
  agentCreated: number;
  existing: number;
  failed: WorkflowMigrationFailure[];
}

export interface HumanPlaybackAssist {
  stepSeq: number;
  kind: string;
  detail: string;
}

export interface HumanPlaybackResult {
  completed: number;
  total: number;
  failedStep: number | null;
  error: string | null;
  variables: Record<string, string>;
  aiFixes?: HumanPlaybackAssist[];
  restarts?: number;
  /** The tab the run ended on - the recorder adopts it for continued work. */
  finalPageId?: string | null;
  /** Provider-billed usage per answering model (empty = fully free run). */
  usage?: UsageSlice[] | null;
  /** Billed micro-dollars; null = a slice has no known price. */
  costMicroUsd?: number | null;
  costExact?: boolean | null;
  /** AI step seqs with a convertible promotion verdict from this run. */
  promotableAiSteps?: number[] | null;
}

/** One replay step converted from an AI-performed browser action. */
export interface MaterializedStep {
  kind: string;
  url?: string | null;
  selector?: string | null;
  locator?: unknown | null;
  value?: string | null;
  key?: string | null;
  meta?: Record<string, string> | null;
  variable?: string | null;
  attribute?: string | null;
}

/** One promoted replay step: the cached browser action + data provenance. */
export interface PromotedStep {
  step: MaterializedStep;
  /** Runs free | Re-reads live… | Cleans: <op> | Re-reads live page. */
  origin: string;
  transform?: ValueTransform | null;
}

/** One AI step's promotion verdict ("Save actions as steps"). */
export interface PromotedCandidate {
  stepSeq: number;
  /** Bound run evidence: applying refuses if this subtask changed. */
  sourcePrompt?: string | null;
  sourceLabel?: string | null;
  steps: PromotedStep[];
  convertible: boolean;
  reason: string;
  /** Caveat on convertible verdicts (e.g. the answer text is not reproduced). */
  note?: string | null;
  /** The cached copy keeps the original AI step after the promoted prefix. */
  residualAi?: boolean | null;
}

/** A newly saved "(cached)" copy of a recording. */
export interface PromotedCopy {
  recordingId: string;
  name: string;
  steps: number;
}

/** One live event from a replay run (`human-replay://progress` channel). */
export interface HumanReplayProgress {
  runId: string;
  /** started | step | healing | ai_call | ai_answer | finished | cancelled */
  event: string;
  message: string;
  stepSeq?: number | null;
  stepIndex?: number | null;
  stepTotal?: number | null;
  ok?: boolean | null;
}

// --- Task recordings (recording/playback) ------------------------------------

export type RecordingStatus = "completed" | "partial";

/** A snapshot ref resolved to its stable CSS selector at record time. */
export interface RecordingRefSelector {
  refId: string;
  selector: string;
}

/** One captured tool call: exact arguments, exact result, page context. */
export interface RecordingStep {
  seq: number;
  tool: string;
  arguments: unknown;
  result: unknown;
  status: StepStatus;
  errorCode: string | null;
  durationMs: number;
  pageId: string | null;
  pageUrl: string | null;
  refSelectors: RecordingRefSelector[];
}

export type CompiledSource = "agent_run" | "human_recording";

export type StepMode = "deterministic" | "query" | "intelligence" | "skipped_planning_read";

export interface StepModeEntry {
  seq: number;
  mode: StepMode;
}

export type ValueProvenance = "user_provided" | "page_produced" | "model_invented";

export interface ProvenanceEntry {
  seq: number;
  argPath: string;
  provenance: ValueProvenance;
  role?: string | null;
  recordedValue: string;
}

export interface CompileStats {
  sourceSteps: number;
  queryCount: number;
  edgeCount: number;
  roleCount: number;
  locatorCount: number;
  provenanceCount: number;
  intelligenceCount: number;
}

export interface CompiledQueryNode {
  seq: number;
  kind: string;
  expr?: string | null;
  roles: string[];
}

/** The compiled IR: how a recording replays without the AI. */
export interface CompiledTask {
  schemaVersion: number;
  recordingId: string;
  compiledAtMs: number;
  source: CompiledSource;
  nodes: CompiledQueryNode[];
  provenance: ProvenanceEntry[];
  stepModes: StepModeEntry[];
  stats: CompileStats;
}

/** The compiled task: provenance + the ordered, replayable step stream. */
export interface TaskRecording {
  schemaVersion: number;
  recordingId: string;
  sourceExecutionId: string;
  agentId: string;
  agentName: string;
  profileId: string;
  engine: string | null;
  goal: string;
  status: RecordingStatus;
  recordedAtMs: number;
  startedAtMs: number;
  finishedAtMs: number;
  durationMs: number;
  steps: RecordingStep[];
}

export interface ModelInfo {
  id: string;
  supportsTools: boolean;
  contextWindow: number | null;
  vision: boolean;
}

export interface AdapterStatus {
  providerId: AgentProviderKind;
  displayName: string;
  streaming: boolean;
  configured: boolean;
  models: ModelInfo[];
  /** Model id the user chose for this provider. `null` means the runtime falls
   * back to the catalog's first entry. */
  selectedModel: string | null;
  /** True for the user's default provider (fallback target). */
  isDefault?: boolean;
  error: string | null;
}

export type AgentEventPayload =
  | { type: "EXECUTION_STARTED"; executionId: string; agentId: string; profileId: string }
  | { type: "PHASE_CHANGED"; executionId: string; phase: string }
  | { type: "TURN_STARTED"; executionId: string; seq: number }
  | {
      type: "OBSERVATION_CREATED";
      executionId: string;
      seq: number;
      level: ObservationLevel;
    }
  | {
      type: "MODEL_COMPLETED";
      executionId: string;
      seq: number;
      durationMs: number;
    }
  | {
      type: "STEP_FINISHED";
      executionId: string;
      seq: number;
      tool: string;
      status: StepStatus;
      durationMs: number;
    }
  | { type: "TOOL_REQUESTED"; executionId: string; seq: number; tool: string }
  | { type: "RECOVERY_STARTED"; executionId: string; attempt: number }
  | {
      type: "RECOVERY_COMPLETED";
      executionId: string;
      attempt: number;
      outcome: string;
    }
  | {
      type: "EXECUTION_FINISHED";
      executionId: string;
      agentId: string;
      status: ExecutionStatus;
      errorCode: string | null;
      usage: ModelUsage;
      costMicroUsd?: number | null;
      costExact: boolean;
    }
  // Stage 21 memory events (ids/counts only — never item content).
  | {
      type: "MEMORY_SAVED";
      executionId: string;
      agentId: string;
      memoryId: string;
      created: boolean;
    }
  | { type: "MEMORY_DENIED"; executionId: string; agentId: string; reasonCode: string }
  | { type: "MEMORY_DELETED"; agentId: string; memoryId: string }
  | { type: "MEMORY_CLEARED"; agentId: string; count: number }
  // Stage 22 permission/HITL events (ids + policy labels only — never payloads).
  | {
      type: "APPROVAL_REQUESTED";
      executionId: string;
      agentId: string;
      approvalId: string;
      tool: string;
      risk: string;
      reason: string;
    }
  | {
      type: "APPROVAL_RESOLVED";
      executionId: string;
      agentId: string;
      approvalId: string;
      outcome: string;
    }
  | { type: "EXECUTION_PAUSED"; executionId: string }
  | { type: "EXECUTION_RESUMED"; executionId: string };

/** One sanitized trace event (ids/kinds/statuses/durations only — never page content). */
export interface TraceEvent {
  seq: number;
  tsMs: number;
  kind: string;
  phase?: string;
  tool?: string;
  status?: string;
  durationMs?: number;
  errorCode?: string;
  targetId?: string;
}

// ---------------------------------------------------------------------------
// Stage 23: task system (durable unit of work; definitions vs attempts).
// ---------------------------------------------------------------------------

export type TaskStatus =
  | "draft"
  | "ready"
  | "scheduled"
  | "disabled"
  | "expired"
  | "queued"
  | "running"
  | "paused"
  | "cancelling"
  | "retrying"
  | "completed"
  | "failed"
  | "cancelled";

export type AttemptStatus = "running" | "completed" | "failed" | "cancelled" | "interrupted";

export type TaskPriority = "low" | "normal" | "high" | "critical";
export type OutputPolicy = "save_result";
export type ExecutionTarget = "auto" | "desktop" | "cloud" | "workflow" | "recording";

export interface TaskRetryPolicy {
  maxAttempts: number;
  backoffMs: number;
}

export interface TaskConstraints {
  timeoutMs?: number | null;
  requiredEngine?: string | null;
}

/** One external destination for a finished attempt (Stage 25, Composio).
 * `arguments` supports `{task}`, `{status}`, `{summary}` placeholders. */
export interface DeliveryChannel {
  id: string;
  toolkit: string;
  toolSlug: string;
  connectedAccountId?: string | null;
  arguments: Record<string, unknown>;
}

export interface TaskDelivery {
  /** Keres Remote push/in-app alerts for this task. */
  remote?: boolean;
  channels: DeliveryChannel[];
}

export type DeliveryStatus = "pending" | "delivered" | "failed" | "skipped";

export interface DeliveryRecord {
  deliveryId: string;
  taskId: string;
  attemptId: string;
  channelId: string;
  toolSlug: string;
  status: DeliveryStatus;
  attempts: number;
  idempotencyKey: string;
  errorCode?: string | null;
  createdAtMs: number;
  finishedAtMs?: number | null;
}

export type WatchOpenMode = "same_tab" | "new_tab" | "new_tab_close_after";

export type WatchEventKind =
  | "child_added"
  | "child_removed"
  | "text_changed"
  | "text_matched"
  | "attribute_changed"
  | "element_appeared"
  | "element_hidden";

export interface WatchTarget {
  selector: string;
  locator?: Locator | null;
  frameSelector?: string | null;
}

export interface WatchFilter {
  contains?: string | null;
  regex?: string | null;
  caseSensitive?: boolean;
}

export interface WatchHealth {
  reloadAfterMinutes?: number;
  watchdogMinutes?: number;
}

export interface WatchField {
  name: string;
  label?: string;
  selector: string;
  attribute?: string;
  scope?: "item" | "page";
}

export interface WatchTrigger {
  watcherId: string;
  profileId: string;
  pageUrl: string;
  target: WatchTarget;
  event: WatchEventKind;
  filter?: WatchFilter | null;
  cooldownMs: number;
  alertIncludeText: boolean;
  health: WatchHealth;
  attribute: string;
  itemKeyAttribute: string;
  /** Defaults to same_tab when absent (older tasks). */
  openMode?: WatchOpenMode;
  itemSelector?: string | null;
  listEdge?: "any" | "top" | "bottom";
  ignoreScrollMs?: number;
  /** Details read from each new item; exposed as {{item_<name>}}. */
  fields?: WatchField[] | null;
}

export type WatchPhase = "stopped" | "arming" | "armed" | "paused" | "running" | "needs_attention";

export interface WatchStatus {
  taskId: string;
  watcherId: string;
  taskName: string;
  profileId: string;
  pageUrl: string;
  selector: string;
  event: WatchEventKind;
  phase: WatchPhase;
  armed: boolean;
  paused: boolean;
  sessionId: string;
  pageId: string;
  lastEventAtMs: number;
  lastError: string;
  eventCount: number;
  itemCount: number;
  lastCheckAtMs: number;
  pending: number;
  updatedAtMs: number;
}

export interface WatchEvent {
  watcherId: string;
  event: WatchEventKind;
  key: string;
  text: string;
  matchGroup: string;
  /** Sanitized item URL, when the watched item has one. */
  href?: string;
  url: string;
  title: string;
  tsMs: number;
  fields?: Record<string, string>;
}

export interface WatchEventResult {
  event: WatchEvent;
  queued: boolean;
}

export interface WatchEventSummary {
  atMs: number;
  event: WatchEventKind;
  key: string;
  summary: string;
  url: string;
  attemptId?: string | null;
}

export interface PickedTarget {
  selector: string;
  tag: string;
  text: string;
  role?: string | null;
  name?: string | null;
  href?: string | null;
  pageUrl?: string | null;
  pageMode?: "spa" | "static" | string | null;
  itemCount?: number;
  itemSelector?: string | null;
  itemTag?: string | null;
  keyAttribute?: string | null;
  sampleKey?: string | null;
  samples?: string[] | null;
  attribute?: string | null;
}

export interface WatchPreview {
  profileId: string;
  sessionId: string;
  pageId: string;
  pageUrl: string;
}

export interface PageOutlineNode {
  id: string;
  label: string;
  description: string;
  selector: string;
  itemSelector?: string | null;
  itemCount: number;
  stability: "stable" | "good" | "fragile" | string;
  role: string;
  tag: string;
  sample: string;
  depth: number;
  suggested: boolean;
}

export interface PageOutline {
  pageUrl: string;
  pageTitle: string;
  suggestions: string[];
  nodes: PageOutlineNode[];
}

export type WatchEventPayload =
  | { type: "ARMED"; taskId: string; watcherId: string; phase: string }
  | { type: "DISARMED"; taskId: string; watcherId: string }
  | { type: "PAUSED"; taskId: string; watcherId: string }
  | { type: "RESUMED"; taskId: string; watcherId: string }
  | {
      type: "TRIGGERED";
      taskId: string;
      watcherId: string;
      eventType: WatchEventKind;
      key: string;
      summary: string;
    }
  | { type: "QUEUED"; taskId: string; watcherId: string; pending: number }
  | {
      type: "NEEDS_ATTENTION";
      taskId: string;
      watcherId: string;
      code: string;
      message: string;
    };

export interface TaskDefinition {
  id: string;
  name: string;
  description: string;
  agentId: string;
  goal: string;
  instructions: string;
  priority: TaskPriority;
  outputPolicy: OutputPolicy;
  /** Stage 25 external delivery. Absent = Keres-only. */
  delivery?: TaskDelivery | null;
  executionTarget: ExecutionTarget;
  /** Cloud copy (ADR-071): id of the desktop task this copy came from. */
  cloudCopyOf?: string | null;
  /** Canonical workflow reference (ADR-074). */
  workflowId?: string | null;
  workflowRevision?: number | null;
  constraints: TaskConstraints;
  retry: TaskRetryPolicy;
  dependsOn: string[];
  /** Saved recording replayed LLM-free when `executionTarget` is recording or cloud. */
  recordingId?: string | null;
  /** Stage 24 schedule (embedded). Absent = manual run-now task. */
  schedule?: TaskSchedule | null;
  /** Live page triggers. Empty = not watching. */
  watches?: WatchTrigger[];
  status: TaskStatus;
  version: number;
  createdAtMs: number;
  updatedAtMs: number;
  schemaVersion: number;
}

/** Why an attempt exists. Absent on pre-scheduler attempts (= manual). */
export type TriggerSource = "manual" | "scheduled" | "watch" | "event";

export interface AttemptTrigger {
  source: TriggerSource;
  scheduledForMs?: number | null;
  occurrenceId?: string | null;
  watcherId?: string | null;
  watchEventKey?: string | null;
  watchEventType?: string | null;
  triggerId?: string | null;
  eventId?: string | null;
}

/** One execution attempt of a task. Immutable once terminal. */
export interface TaskAttemptTraceEvent {
  schemaVersion?: number;
  seq: number;
  tsMs?: number;
  traceId?: string;
  kind: string;
  stepSeq?: number | null;
  stepIndex?: number | null;
  stepTotal?: number | null;
  ok?: boolean | null;
  summary?: string;
}

export interface TaskAttemptTrace {
  executionId: string;
  taskId?: string;
  attemptId?: string;
  attemptStatus?: string;
  events: TaskAttemptTraceEvent[];
  returned?: number;
  truncated?: boolean;
  missing?: boolean;
}

export interface AttemptRecord {
  attemptId: string;
  taskId: string;
  taskVersion: number;
  attemptNumber: number;
  agentId: string;
  agentExecutionId?: string | null;
  prompt: string;
  /** Stage 24 origin stamp. Absent = pre-scheduler manual attempt. */
  trigger?: AttemptTrigger | null;
  status: AttemptStatus;
  queuedAtMs: number;
  startedAtMs?: number | null;
  finishedAtMs?: number | null;
  error?: FailureInfo | null;
  resultSummary?: string | null;
  /** Step-by-step run history (scheduled replays). Structural lines only. */
  runLog?: string[] | null;
  /** Provider-billed totals copied from the execution record at finalize. */
  usage?: ModelUsage | null;
  model?: string | null;
  provider?: string | null;
  costMicroUsd?: number | null;
  costExact?: boolean | null;
}

// --- Stage 24: scheduler ----------------------------------------------------

export type ScheduleKind = "once" | "daily" | "weekly" | "monthly" | "interval" | "cron";
export type MissedRunPolicy = "skip" | "run_on_recovery";
export type MonthDayPolicy = "skip" | "run_last_day";

/** Authoring half of a schedule: everything the user chooses. */
export interface ScheduleRequest {
  kind: ScheduleKind;
  /** IANA timezone name (e.g. "Africa/Lagos"), preserved verbatim. */
  timezone: string;
  /** Wall-clock offset in minutes (from `Intl.DateTimeFormat`). */
  utcOffsetMinutes: number;
  runAtMs?: number | null;
  hour?: number | null;
  minute?: number | null;
  daysOfWeek?: number[] | null;
  dayOfMonth?: number | null;
  monthPolicy?: MonthDayPolicy | null;
  intervalMs?: number | null;
  cronExpr?: string | null;
  startAtMs?: number | null;
  endAtMs?: number | null;
  missedPolicy?: MissedRunPolicy | null;
  misfireGraceMs?: number | null;
  maxCatchUp?: number | null;
}

export interface ScheduledOccurrence {
  scheduledForMs: number;
  occurrenceId: string;
}

/** Persisted schedule: authoring inputs + scheduler-owned runtime state. */
export type TaskSchedule = ScheduleRequest & {
  anchorMs?: number | null;
  paused: boolean;
  nextRunAtMs?: number | null;
  lastTriggeredAtMs?: number | null;
  lastOccurrenceId?: string | null;
  pendingOccurrence?: ScheduledOccurrence | null;
  triggerCount: number;
  schemaVersion: number;
};

export interface TaskCreateRequest {
  name: string;
  description: string;
  agentId: string;
  goal: string;
  instructions: string;
  priority?: TaskPriority | null;
  outputPolicy?: OutputPolicy | null;
  /** Stage 25 external delivery. Absent = Keres-only. */
  delivery?: TaskDelivery | null;
  executionTarget?: ExecutionTarget | null;
  constraints?: { timeoutMs?: number | null; requiredEngine?: string | null } | null;
  retry?: { maxAttempts: number; backoffMs: number } | null;
  dependsOn?: string[] | null;
  /** Compiled task-recording id for `executionTarget = "recording"` (LLM-free replay). */
  recordingId?: string | null;
  /** Canonical workflow reference (ADR-074). */
  workflowId?: string | null;
  workflowRevision?: number | null;
  watches?: WatchTrigger[];
}

/** Task lifecycle events (`task://event`). Ids/statuses only — never goals,
 * prompts, results, or page content. */
export type TaskEventPayload =
  | { type: "CREATED"; taskId: string }
  | { type: "UPDATED"; taskId: string; version: number }
  | { type: "DELETED"; taskId: string }
  | { type: "VALIDATED"; taskId: string }
  | { type: "QUEUED"; taskId: string; priority: TaskPriority }
  | {
      type: "STARTED";
      taskId: string;
      attemptId: string;
      attemptNumber: number;
    }
  | { type: "PAUSED"; taskId: string }
  | { type: "RESUMED"; taskId: string }
  | { type: "CANCELLING"; taskId: string }
  | { type: "CANCELLED"; taskId: string }
  | { type: "COMPLETED"; taskId: string; attemptId: string }
  | {
      type: "FAILED";
      taskId: string;
      attemptId: string;
      errorCode: string | null;
    }
  | {
      type: "RETRYING";
      taskId: string;
      attemptNumber: number;
      nextAttemptNumber: number;
      backoffMs: number;
    }
  | { type: "REARMED"; taskId: string }
  | { type: "SCHEDULE_SET"; taskId: string; nextRunAtMs: number | null }
  | { type: "SCHEDULE_CLEARED"; taskId: string }
  | { type: "SCHEDULE_PAUSED"; taskId: string }
  | { type: "SCHEDULE_RESUMED"; taskId: string; nextRunAtMs: number | null }
  | { type: "SCHEDULE_DISABLED"; taskId: string }
  | { type: "SCHEDULE_ENABLED"; taskId: string; nextRunAtMs: number | null }
  | {
      type: "SCHEDULE_TRIGGERED";
      taskId: string;
      occurrenceId: string;
      scheduledForMs: number;
    }
  | { type: "SCHEDULE_MISSED"; taskId: string; scheduledForMs: number }
  | { type: "SCHEDULE_SKIPPED"; taskId: string; scheduledForMs: number }
  | { type: "SCHEDULE_EXPIRED"; taskId: string }
  | {
      type: "ATTEMPT_PROGRESS";
      executionId: string;
      seq: number;
      kind: string;
      stepSeq?: number | null;
      stepIndex?: number | null;
      stepTotal?: number | null;
      ok?: boolean | null;
      summary: string;
    }
  | {
      type: "ATTEMPT_FINISHED";
      taskId: string;
      attemptId: string;
      status: AttemptStatus;
      errorCode: string | null;
    }
  | {
      type: "DELIVERY_FINISHED";
      taskId: string;
      attemptId: string;
      deliveryId: string;
      channelId: string;
      status: string;
      errorCode: string | null;
    };

// --- Stage 25: external integrations (Composio) -------------------------------

export type ConnectorHealth = "healthy" | "degraded" | "auth_required" | "disconnected";

export interface IntegrationsStatus {
  configured: boolean;
  health: ConnectorHealth;
  accountCount: number;
  /** Saved-key length (truncated-paste diagnostic). Never the key. */
  keyLen?: number | null;
  /** "managed" = Keres platform via backend; "byo" = own key (ADR-072). */
  mode?: IntegrationTransportMode;
}

/** Stored transport preference; `auto` resolves to BYO when a key exists. */
export type IntegrationMode = "auto" | "managed" | "byo";
export type IntegrationTransportMode = "managed" | "byo";

/** Free-trial meter (ADR-039): pro/grandfathered are unlimited (no meter),
 * trial counts down the monthly runs, unenrolled means no doc yet. */
export type TrialState = "pro" | "grandfathered" | "trial" | "unenrolled";

export interface TrialStatus {
  state: TrialState;
  used: number;
  quota: number;
}

export interface ToolkitInfo {
  slug: string;
  name: string;
}

export type IntegrationActionClass = "read" | "write" | "destructive";

export interface IntegrationTool {
  slug: string;
  toolkit: string;
  name: string;
  description: string;
  actionClass: IntegrationActionClass;
}

export type ConnectedAccountStatus = "active" | "inactive" | "expired" | "connecting" | "error";

export interface ConnectedAccount {
  id: string;
  toolkit: string;
  status: ConnectedAccountStatus;
  /** Administrative switch, independent of status: an active account can be paused. */
  disabled: boolean;
}

export interface LinkSession {
  id: string;
  redirectUrl: string;
}

export interface AuthConfig {
  id: string;
  toolkit: string;
  name: string;
  authScheme: string;
  managed: boolean;
  enabled: boolean;
}

export interface ServiceLink {
  accountId: string;
  redirectUrl: string;
  toolkit: string;
  authConfigName: string;
}

/** One credential field a service asks for (names come from Composio). */
export interface ToolkitAuthField {
  name: string;
  label: string;
  secret: boolean;
  required: boolean;
}

/** One way to sign in: browser OAuth or a pasted credential. */
export interface ToolkitAuthMethod {
  mode: string;
  name: string;
  hintUrl?: string | null;
  fields: ToolkitAuthField[];
}

/** How a service signs in (managed OAuth, credential methods, or both). */
export interface ToolkitAuth {
  slug: string;
  name: string;
  managedOauth: boolean;
  methods: ToolkitAuthMethod[];
  guideUrl?: string | null;
}

export interface ExecuteToolResult {
  successful: boolean;
  preview: string;
  error?: string | null;
}

// --- Stage 26: Keres account & licensing --------------------------------------
// IPC-safe shapes only: no tokens, no emails, no secrets. The refresh token
// lives in the OS keyring and never crosses this boundary.

export type KeresPlan = "free" | "plus" | "pro";

export interface AuthStatus {
  signedIn: boolean;
  displayLabel?: string | null;
  plan: KeresPlan;
  /** True when the cached Pro entitlement is past revalidation age but
   * still inside the 30-day grace window. Warning, not a denial. */
  stale: boolean;
  deviceCount: number;
  /** Free = capped (3); Pro = null (unlimited). */
  profileCap?: number | null;
  syncAvailable: boolean;
  cliAvailable: boolean;
  /** True while this machine waits for owner approval (ADR-040). Optional
   * so older backends still parse; absent means not pending. */
  approvalRequired?: boolean;
  /** True while the operator suspended the whole account (ADR-041).
   * Optional; absent means clear. */
  suspended?: boolean;
  /** Operator-authored notice shown in-app on suspended machines. */
  suspendedMessage?: string;
}

export interface SignInLink {
  linkId: string;
  url: string;
  expiresAtMs: number;
}

/**
 * Disconnect-everything wipe report (auth_disconnect_all): plain-language
 * item names only — never key material or identifiers.
 */
export interface DisconnectAllReport {
  cleared: string[];
  failed: string[];
}

export interface AuthDevice {
  deviceId: string;
  name: string;
  platform: string;
  revoked: boolean;
  lastSeenMs: number;
  isThisDevice: boolean;
  /** Interfaces seen on this machine ("desktop" and/or "cli"). Optional so
   * older cached payloads still parse; absent means unknown. */
  clientsSeen?: string[];
  /** True while this machine waits for owner approval (ADR-040). */
  pending: boolean;
  /** Trust standing from the last registry sync (local rows only). */
  status?: string;
  /** Last interface that registered the row server-side. */
  client?: string;
  /** 2-letter country of the last heartbeat (never an IP). */
  lastCountry?: string;
}

export interface EntitlementInfo {
  plan: KeresPlan;
  profileCap?: number | null;
  syncEnabled: boolean;
  cliEnabled: boolean;
  cloudEnabled: boolean;
  stale: boolean;
  validUntilMs: number;
}

/** Premium-gated feature keys (must match the Rust `Feature::from_key`). */
export type GatedFeature = "profiles.unlimited" | "sync" | "cli" | "cloud";

/**
 * Account-server state (Settings → Keres account → Advanced).
 * `mode` is "connected" when sign-in goes to a server, "local" for
 * local-only. `url` is null in local mode; `envOverride` means
 * KERES_BACKEND_URL is in force and the stored setting is dormant.
 */
export interface BackendInfo {
  mode: "connected" | "local";
  url: string | null;
  defaultUrl: string;
  envOverride: boolean;
}

// ---- Workspace backup & restore (Stage 30) ----

export interface BackupScopeSelection {
  profileIds?: string[] | null;
  includeAgents: boolean;
  includeTasks: boolean;
  includeConfig: boolean;
  includeEnterprise: boolean;
  includeRecordings: boolean;
}

export interface BackupCreateRequest extends BackupScopeSelection {
  outputPath: string;
  encrypt: boolean;
  password?: string | null;
}

export interface BackupUsage {
  created: number;
  limit: number | null;
  remaining: number | null;
  isPro: boolean;
}

export interface BackupHistoryEntry {
  backupId: string;
  createdAtMs: number;
  appVersion: string;
  encrypted: boolean;
  profiles: number;
  files: number;
  totalPlainBytes: number;
  archiveBytes: number;
  archiveSha256: string;
  destination: string;
}

export interface BackupInspectReport {
  backupId: string;
  exportedAtMs: number;
  appVersion: string;
  encrypted: boolean;
  profiles: string[];
  agents: boolean;
  tasks: boolean;
  config: boolean;
  enterprise: boolean;
  recordings: boolean;
  fileCount: number;
  totalPlainBytes: number;
  keyringRefs: string[];
  warnings: string[];
}

export interface BackupVerifyReport {
  backupId: string;
  valid: boolean;
  fileCount: number;
  checkedFiles: number;
  failures: string[];
}

export interface BackupRestoreReport {
  restoredProfiles: string[];
  restoredAgents: string[];
  restoredTasks: string[];
  restoredConfig: boolean;
  restoredEnterprise: boolean;
  skippedExisting: string[];
  needsReauth: string[];
}

export interface BackupRestoreRequest {
  path: string;
  only: string[];
  exclude: string[];
  replace: boolean;
  renameProfileTo?: string | null;
  password?: string | null;
}

export interface SingleVaultInfo {
  vaultProfile: string;
  vaultTargetOs: string;
  vaultEngine: string;
  warnings: string[];
}

export interface SingleRestoreReport {
  profileId: string;
  profileName: string;
  vault: SingleVaultInfo | null;
}

export interface BackupPeek {
  format: string;
  backupId: string | null;
  profileName: string | null;
  profileId: string | null;
  encrypted: boolean;
  hasVault: boolean;
  integrity: boolean;
}

// ---- Operator broadcasts (Stage 31) ----

export type BroadcastPriority = "low" | "normal" | "high";

/** One announcement merged with local read state. */
export interface BroadcastFeedItem {
  id: string;
  title: string;
  body: string;
  priority: string;
  audiences: string[];
  link: string | null;
  createdAtMs: number;
  seen: boolean;
  dismissed: boolean;
}

// --- Keres Cloud (Stage 31, ADR-060) ---------------------------------------

export interface CloudMachineSpecs {
  cpu: string;
  memoryMb: number;
  storageGb: number;
  region: string;
}

export type CloudPack = "efficient" | "balanced" | "power";

export type CloudConnectionMode = "automatic" | "fixed";

export interface CloudLocation {
  code: string;
  name: string;
  country: string;
  geoRegion: string;
  dataRateGroup: "standard" | "regional" | "premium";
  requiresPaidPlan: boolean;
}

export interface CloudNetworkUsage {
  id: string;
  appName: string;
  region: string;
  kind: "fixed_ip" | "data";
  bytes: number;
  hours: number;
  providerCostMicros: number;
  credits: number;
  periodStartMs: number;
  periodEndMs: number;
  createdAtMs: number;
}

export interface CloudNetworkUsageSummary {
  entries: CloudNetworkUsage[];
  totalCredits: number;
  totalBytes: number;
  totalHours: number;
  fixedIpCredits: number;
  dataCredits: number;
  dataBytes: number;
  fixedIpHours: number;
}

export interface CloudNetworkRun {
  instanceId: string;
  machineId: string;
  profileGroupId: string;
  bytes: number;
}

export interface CloudNetworkRuns {
  windowStartMs: number;
  totalBytes: number;
  totalRuns: number;
  runs: CloudNetworkRun[];
}

export interface CloudMachine {
  machineId: string;
  provider: string;
  profileGroupId: string;
  region: string;
  size: string;
  volumeGb?: number;
  keyMode: "device" | "escrow";
  connectionMode?: CloudConnectionMode;
  fixedIp?: string;
  state: "stopped" | "waking" | "running" | "idle" | "stopping" | "error";
  imageVersion: string;
  runnerVersion?: string;
  taskSchemaVersion?: number;
  readyAtMs?: number;
  lastWakeAtMs: number;
  lastSleepAtMs: number;
  /** Kept awake for live watches (monthly add-on or BYO). */
  alwaysOn?: boolean;
  specs?: CloudMachineSpecs;
}

export interface CloudFileEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  updatedMs: number;
  contentType: string | null;
}

export interface CloudFilesList {
  path: string;
  entries: CloudFileEntry[];
  usageBytes: number;
  quotaBytes: number;
}

export interface CloudJob {
  jobId: string;
  machineId: string;
  taskId: string;
  taskName?: string;
  scheduleLabel?: string;
  occurrenceId: string;
  kind: "scheduled" | "manual" | "interactive" | "event";
  state:
    | "queued"
    | "waking"
    | "claimed"
    | "running"
    | "completed"
    | "failed"
    | "needs_login"
    | "needs_unlock"
    | "cancelled"
    | "missed";
  errorCode: string | null;
  summary: string;
  progressPhase?: string;
  progressUpdatedAtMs?: number;
  failureContext?: {
    profileId?: string;
    failureUrl?: string;
    startUrl?: string;
    screenshotPath?: string;
    summary?: string;
    errorCode?: string;
    capturedAtMs?: number;
  } | null;
  createdAtMs: number;
  notBeforeMs?: number;
  finishedAtMs: number | null;
}

export interface CloudSchedule {
  scheduleId: string;
  taskId: string;
  taskName?: string;
  scheduleLabel?: string;
  profileGroupId: string;
  recurrence: string;
  periodMs: number;
  runAtMs: number;
  wakeAtMs: number;
  endAtMs: number | null;
  timezone: string;
  missedPolicy: string;
  state: string;
  lastFiredAtMs?: number;
  lastError?: string;
  missedCount?: number;
}

export interface CloudCaps {
  monthlyMinutes: number;
  maxJobMinutes: number;
  wakeBufferMs: number;
  bootDeadlineMs: number;
  volumeGb?: number;
  cloudFilesQuotaBytes?: number;
}

export interface CloudAddons {
  pack?: CloudPack;
  includedComputeMinutes?: number;
  monthlyComputeQuantity: number;
  addonComputeMinutes?: number;
  oneTimeComputeMinutes: number;
  oneTimeExpiresAtMs: number;
  monthlyStorageQuantity?: number;
  monthlyStorage: boolean;
  storageAddonGb?: number;
  oneTimeStorageUntilMs: number;
  periodStartMs?: number;
  periodEndMs: number;
  cloudFilesUsageBytes?: number;
  cloudFilesQuotaBytes?: number;
  alwaysOnActive?: boolean;
  alwaysOnPeriodEndMs?: number;
}

export interface CloudUsageBreakdown {
  jobMinutes: number;
  interactiveMinutes: number;
  remainingMinutes: number;
}

export interface CloudWorkspaceSettings {
  accountId: string;
  workspaceId: string;
  maxJobMinutes: number;
  browserSessionMinutes: number;
  defaultProfileId: string;
  updatedAtMs: number;
}

export interface CloudStatus {
  enabled: boolean;
  settings?: CloudWorkspaceSettings;
  machines: CloudMachine[];
  jobs: CloudJob[];
  schedules?: CloudSchedule[];
  usageMinutes: number;
  usage?: CloudUsageBreakdown;
  periodStartMs?: number;
  caps: CloudCaps;
  addons?: CloudAddons;
  runnerSchemaVersion?: number;
  runnerCompatible?: boolean;
}

export interface CloudSyncResult {
  bundleId: string;
  bytes: number;
  keyMode: "device" | "escrow";
}

export type CloudProfileSyncState =
  | "noCloud"
  | "upToDate"
  | "cloudNewer"
  | "localNewer"
  | "conflict"
  | "pulled"
  | "uploaded"
  | "pending"
  | "unavailable"
  | "running";

export interface CloudProfilePullResult {
  bundleId: string;
  source: string;
  bytes: number;
  createdAtMs: number;
  applied: boolean;
  localUpdatedAtMs: number;
  state: CloudProfileSyncState;
}

export interface CloudProfileSyncStatus {
  profileId: string;
  state: CloudProfileSyncState;
  bundleId: string | null;
  source: string | null;
  bytes: number;
  createdAtMs: number;
  localUpdatedAtMs: number;
  pending: boolean;
  message: string;
}

export interface CloudEnrollResult {
  machineId: string;
  token: string;
  controlUrl: string;
  runCommand: string;
}

export interface CloudRemotePasskey {
  id: string;
  label: string;
  passkey?: string;
  deviceId?: string;
  deviceName?: string;
  createdAt?: string;
  lastUsedAt?: string | null;
}

export interface CloudRemoteLogin {
  sessionId: string;
  profileId?: string;
  transport?: "selkies" | "novnc";
  streamUrl?: string;
  viewUrl: string;
  websocketUrl?: string;
  wsUrl?: string;
  controlUrl?: string;
  token: string;
  expiresAtMs: number;
}

export interface CloudRemoteLoginStatus {
  sessionId: string;
  state: string;
  phase: string;
  errorCode: string;
  errorMessage: string;
  expiresAtMs: number;
  stateStatus?: string;
  stateError?: string;
  stateSavedAtMs?: number;
  streamAvailable?: boolean;
  streamErrorCode?: string;
  streamErrorMessage?: string;
  saveProgress?: string;
  saveRetryAvailable?: boolean;
}

export type TaskTriggerKind = "app_event" | "webhook";
export type TaskTriggerState = "draft" | "active" | "paused" | "error";

export interface TriggerSampleField {
  path: string;
  label: string;
  value: string;
  token: string;
}

export interface TaskTrigger {
  triggerId: string;
  workspaceId: string;
  taskId: string;
  taskName: string;
  profileGroupId: string;
  name: string;
  kind: TaskTriggerKind;
  provider: "composio" | "custom";
  enabled: boolean;
  state: TaskTriggerState;
  providerSlug: string;
  providerEventName: string;
  connectedAccountId: string;
  providerTriggerId: string;
  publicId: string;
  hookUrl?: string;
  signingSecret?: string;
  sampleFields: TriggerSampleField[];
  sampleAtMs: number;
  overlapPolicy: "queue" | "skip";
  cooldownSeconds: number;
  maxPending: number;
  lastEventAtMs: number;
  lastError: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface TriggerCatalogEvent {
  slug: string;
  name: string;
  description: string;
  toolkit: string;
  toolkitName: string;
  mechanism: "webhook" | "poll" | "unknown";
  configSchema: Record<string, unknown>;
  samplePayload: unknown;
}

export interface TriggerEventRecord {
  eventId: string;
  triggerId: string;
  provider: "composio" | "custom";
  providerEventId: string;
  eventType: string;
  status: "sample" | "queued" | "duplicate" | "ignored" | "skipped" | "failed";
  summary: string;
  jobId: string;
  variables: Record<string, string>;
  receivedAtMs: number;
}
