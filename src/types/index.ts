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
}

export interface McpStatus {
  enabled: boolean;
  running: boolean;
  port: number | null;
  url: string | null;
  defaultPreset: McpAccessPreset;
  connections: number;
}

export interface McpUpdates {
  enabled?: boolean;
  port?: number;
  preset?: McpAccessPreset;
}

/** Automation Gateway settings (Stage 12). Authorization shares the MCP
 * access preset: one user choice governs both local automation interfaces. */
export interface GatewaySettings {
  enabled: boolean;
  port: number;
}

export interface DeveloperAccessSettings {
  /** Disclosure toggle for raw CDP/BiDi connection details. Default off. */
  showEndpoints: boolean;
}

export interface GatewayStatus {
  enabled: boolean;
  running: boolean;
  port: number | null;
  url: string | null;
  connections: number;
}

export interface GatewayUpdates {
  enabled?: boolean;
  port?: number;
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
}

export interface ConfigUpdates {
  theme?: Theme;
  language?: string;
  logLevel?: LogLevel;
  feedUrl?: string;
  updatesEnabled?: boolean;
  checkOnStartup?: boolean;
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

export interface MetricsSnapshot {
  launches: MetricsAggregate[];
  launchDetail: SerializedLaunch[];
  starts: MetricsAggregate[];
  operations: MetricsAggregate[];
  healthPass: MetricsAggregate | null;
  security: SecurityCounters;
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
  network?: ProfileNetwork;
  startupUrl?: string;
  headless?: boolean;
  autoRestart?: boolean;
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

export interface EnvironmentOperatingSystem {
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

export type ElementTarget = { type: "locator"; locator: Locator } | { type: "ref"; refId: string };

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
