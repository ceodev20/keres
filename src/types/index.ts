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
}

export interface AppConfig {
  schemaVersion: number;
  application: ApplicationSettings;
  runtime: RuntimeSettings;
  storage: StorageSettings;
  logging: LoggingSettings;
  update: UpdateSettings;
}

export interface ConfigUpdates {
  theme?: Theme;
  language?: string;
  logLevel?: LogLevel;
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
  createdAtMs: number;
  capabilities: RuntimeCapabilities;
  health: RuntimeHealth;
  profileId: string | null;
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
    | "RUNTIME_RESTARTED";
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
}

export interface UpdateProfileRequest {
  name?: string;
  engine?: ProfileEngine;
  environment?: ProfileEnvironment;
  network?: ProfileNetwork;
  startupUrl?: string;
  clearStartupUrl?: boolean;
  headless?: boolean;
}

export interface ProfileEventPayload {
  type:
    | "PROFILE_CREATED"
    | "PROFILE_UPDATED"
    | "PROFILE_DELETED"
    | "PROFILE_LAUNCHED"
    | "PROFILE_STOPPED"
    | "PROFILE_LOCKED"
    | "PROFILE_UNLOCKED";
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
