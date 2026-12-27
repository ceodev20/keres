import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  Building2,
  CreditCard,
  KeyRound,
  RefreshCw,
  ShieldCheck,
  Users,
} from "lucide-react";

type Tab =
  | "overview"
  | "organizations"
  | "ledger"
  | "accounts"
  | "installs"
  | "announcements"
  | "ai"
  | "vault"
  | "leads"
  | "audit"
  | "billing";

interface OrgView {
  orgId: string;
  name: string;
  plan: string;
  ownerAccountId: string;
  createdAt: string;
  billing: {
    sku: string;
    provider: string;
    status: string;
    periodEndMs: number;
    workspaceLimit: number;
  };
  wallet: { balanceCredits: number; reservedCredits: number };
  memberCount: number;
  workspaces: Array<{ id: string; name: string; status: string; personal: boolean }>;
}

interface AccountView {
  id: string;
  displayLabel: string;
  plan: string;
  suspended: boolean;
  deviceActive: number;
  deviceTotal: number;
  subscriptionStatus: string;
  lastActiveMs: number;
}

interface AdminDeviceView {
  deviceId: string;
  name: string;
  platform: string;
  client: string;
  status: string;
  lastSeenMs: number;
  lastCountry: string;
  appVersion: string;
  signInCount: number;
}

interface AdminAccountDetail {
  account: AccountView & {
    proExpiresAtMs: number;
    suspendedReason: string;
    suspendedMessage: string;
    cloudPack: string;
    cloudMachineCount: number;
    cloudScheduleCount: number;
  };
  devices: AdminDeviceView[];
  alerts: string[];
  anomalies: Array<{ key: string; severity: string; message: string }>;
  audit: Array<{ event: string; atMs: number; deviceId?: string }>;
}

interface InstallView {
  installId: string;
  accountId: string | null;
  suspended: boolean;
  appVersion: string;
  os: string;
  country: string;
  lastSeenMs: number;
  createdAtMs: number;
}

interface BroadcastView {
  id: string;
  title: string;
  body: string;
  priority: string;
  audiences: string[];
  createdAtMs: number;
  expiresAtMs: number;
}

interface ProviderView {
  providerId: string;
  label: string;
  baseUrl: string;
  model: string;
  apiKeyRef: string;
  enabled: boolean;
  priority: number;
  supportsZdr: boolean;
  lastTestStatus: string;
  availableModels: Array<{ id: string; label?: string }>;
  modelsFetchedAt: number;
}

interface VaultView {
  keyId: string;
  environment: string;
  provider: string;
  label: string;
  hint: string;
  status: string;
  lastRotatedMs: number;
  lastTestStatus: string;
}

interface VaultCatalogKey {
  keyId: string;
  group: string;
  label: string;
  provider: string;
  required: boolean;
  environment: string;
  configured: boolean;
  status: string;
}

interface LeadView {
  requestId: string;
  createdAtMs: number;
  task: string;
  site: string;
  frequency: string;
  email: string;
  status: "new" | "contacted" | "closed";
  source: string;
  emailAlertStatus: string;
  emailAlertError: string;
}

interface SmtpStatusView {
  host: string;
  port: string;
  username: string;
  from: string;
  configured: boolean;
  passwordConfigured: boolean;
  managementTokenConfigured: boolean;
  leadSender: string;
  leadRecipient: string;
  leadTransportConfigured: boolean;
}

interface AuditView {
  eventId: string;
  accountId: string;
  orgId: string;
  actor: string;
  action: string;
  target: string;
  atMs: number;
}

interface LedgerOverview {
  totals: {
    organizations: number;
    balanceCredits: number;
    reservedCredits: number;
    activeLotCredits: number;
    activeHoldCredits: number;
    ledgerBalance: number;
    lotDriftOrgs: number;
    holdDriftOrgs: number;
    ledgerDriftOrgs: number;
  };
  organizations: Array<Record<string, unknown>>;
}

interface LedgerEntryView {
  entryId: string;
  orgId: string;
  workspaceId: string;
  runId: string;
  kind: string;
  credits: number;
  balanceAfter: number;
  idempotencyKey: string;
  createdAt: string;
  lotId: string;
  providerRef: string;
  actorType: string;
  actorId: string;
  reason: string;
  holdId: string;
  jobId: string;
  sessionId: string;
  provider: string;
  providerCostMicros: number;
  retailCostMicros: number;
  breakdown: Record<string, unknown>;
}

interface OrgLedgerView {
  orgId: string;
  wallet: { balanceCredits: number; reservedCredits: number; updatedAt: string };
  invariants: Record<string, unknown> | null;
  lots: Array<Record<string, unknown>>;
  holds: Array<Record<string, unknown>>;
  ledger: LedgerEntryView[];
  jobs: Array<Record<string, unknown>>;
  sessions: Array<Record<string, unknown>>;
  usage: Array<Record<string, unknown>>;
}
interface BillingStatus {
  mode: "sandbox" | "live";
  productConfigured: boolean;
  plansConfigured: boolean;
  secretConfigured: boolean;
  publicKeyConfigured: boolean;
  missing: string[];
}

interface ProviderDraft {
  id: string | null;
  label: string;
  baseUrl: string;
  apiKey: string;
  model: string;
  enabled: boolean;
  supportsZdr: boolean;
  models: Array<{ id: string; label?: string }>;
}

const EMPTY_PROVIDER: ProviderDraft = {
  id: null,
  label: "",
  baseUrl: "https://",
  apiKey: "",
  model: "",
  enabled: true,
  supportsZdr: false,
  models: [],
};

class ApiFailure extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

function moneyDate(ms: number): string {
  if (!ms) return "-";
  return new Date(ms).toLocaleString();
}

/** Admin keys are ASCII; strip smart quotes, bullets, or newlines from a paste. */
function cleanOperatorKey(value: string): string {
  return value
    .normalize("NFKC")
    .replace(/[^\x21-\x7E]/g, "")
    .trim();
}

export function OperatorPage() {
  const [key, setKey] = useState(() =>
    cleanOperatorKey(sessionStorage.getItem("keres.operator.key") ?? ""),
  );
  const [unlocked, setUnlocked] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [authError, setAuthError] = useState("");
  const [tab, setTab] = useState<Tab>("overview");
  const [loading, setLoading] = useState(false);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [orgs, setOrgs] = useState<OrgView[]>([]);
  const [accounts, setAccounts] = useState<AccountView[]>([]);
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [accountDetail, setAccountDetail] = useState<AdminAccountDetail | null>(null);
  const [installs, setInstalls] = useState<InstallView[]>([]);
  const [broadcasts, setBroadcasts] = useState<BroadcastView[]>([]);
  const [actionBusy, setActionBusy] = useState("");
  const [broadcastDraft, setBroadcastDraft] = useState({
    title: "",
    body: "",
    priority: "normal",
    audience: "all",
    link: "",
  });
  const [providers, setProviders] = useState<ProviderView[]>([]);
  const [vault, setVault] = useState<VaultView[]>([]);
  const [catalog, setCatalog] = useState<VaultCatalogKey[]>([]);
  const [leads, setLeads] = useState<LeadView[]>([]);
  const [smtp, setSmtp] = useState<SmtpStatusView | null>(null);
  const [emailBusy, setEmailBusy] = useState("");
  const [audit, setAudit] = useState<AuditView[]>([]);
  const [ledgerOverview, setLedgerOverview] = useState<LedgerOverview | null>(null);
  const [ledgerOrgId, setLedgerOrgId] = useState("");
  const [orgLedger, setOrgLedger] = useState<OrgLedgerView | null>(null);
  const [ledgerLoading, setLedgerLoading] = useState(false);
  const [ledgerError, setLedgerError] = useState("");
  const [billing, setBilling] = useState<BillingStatus | null>(null);
  const [aiRoute, setAiRoute] = useState<{ mode: string; providerId?: string }>({ mode: "auto" });
  const [selectedOrg, setSelectedOrg] = useState<OrgView | null>(null);
  const [grantSku, setGrantSku] = useState("plan_pro");
  const [grantDays, setGrantDays] = useState("30");
  const [creditAmount, setCreditAmount] = useState("10000");
  const [creditReason, setCreditReason] = useState("Manual operator grant");
  const [providerDraft, setProviderDraft] = useState<ProviderDraft>(EMPTY_PROVIDER);
  const [providerBusy, setProviderBusy] = useState(false);
  const [vaultDraft, setVaultDraft] = useState({ keyId: "", label: "", value: "" });

  async function api<T>(path: string, init?: RequestInit, keyOverride?: string): Promise<T> {
    const operatorKey = cleanOperatorKey(keyOverride ?? key);
    const response = await fetch(`/api${path}`, {
      ...init,
      headers: {
        "content-type": "application/json",
        "x-admin-key": operatorKey,
        ...(init?.headers ?? {}),
      },
    });
    const body = await response.json().catch(() => ({}));
    if (!response.ok) {
      throw new ApiFailure(
        (body as { message?: string }).message ?? `Request failed (${response.status})`,
        response.status,
      );
    }
    return body as T;
  }

  async function unlock() {
    const candidate = cleanOperatorKey(key);
    if (!candidate) {
      setAuthError("Enter a valid admin key (letters, numbers, and punctuation only).");
      return;
    }
    setVerifying(true);
    setAuthError("");
    try {
      await api<BillingStatus>("/v1/admin/billing/status", undefined, candidate);
      sessionStorage.setItem("keres.operator.key", candidate);
      setKey(candidate);
      setUnlocked(true);
    } catch (cause) {
      if (cause instanceof ApiFailure && (cause.status === 401 || cause.status === 403)) {
        setAuthError("Admin key rejected. Check the key and try again.");
      } else {
        setAuthError(cause instanceof Error ? cause.message : "Could not reach the admin API.");
      }
      setUnlocked(false);
    } finally {
      setVerifying(false);
    }
  }

  async function loadOrgLedger(orgId: string) {
    if (!orgId) return;
    setLedgerLoading(true);
    setLedgerError("");
    try {
      setOrgLedger(await api<OrgLedgerView>(`/v1/admin/orgs/${encodeURIComponent(orgId)}/ledger`));
      setLedgerOrgId(orgId);
    } catch (cause) {
      setLedgerError(cause instanceof Error ? cause.message : "Could not load the ledger.");
    } finally {
      setLedgerLoading(false);
    }
  }

  async function loadAll() {
    if (!cleanOperatorKey(key)) return;
    setLoading(true);
    setErrors({});
    const jobs: Array<[string, string, (value: unknown) => void]> = [
      [
        "orgs",
        "/v1/admin/orgs?limit=200",
        (value) => setOrgs((value as { organizations: OrgView[] }).organizations),
      ],
      [
        "accounts",
        "/v1/admin/accounts?limit=200",
        (value) => setAccounts((value as { accounts: AccountView[] }).accounts),
      ],
      [
        "installs",
        "/v1/admin/installs?limit=200",
        (value) => setInstalls((value as { installs: InstallView[] }).installs),
      ],
      [
        "announcements",
        "/v1/admin/notifications",
        (value) => setBroadcasts((value as { notifications: BroadcastView[] }).notifications),
      ],
      [
        "ai",
        "/v1/admin/ai/providers",
        (value) => setProviders((value as { providers: ProviderView[] }).providers),
      ],
      [
        "vault",
        "/v1/admin/vault",
        (value) => setVault((value as { secrets: VaultView[] }).secrets),
      ],
      [
        "catalog",
        "/v1/admin/vault/catalog",
        (value) => setCatalog((value as { keys: VaultCatalogKey[] }).keys),
      ],
      [
        "audit",
        "/v1/admin/audit?limit=100",
        (value) => setAudit((value as { events: AuditView[] }).events),
      ],
      [
        "ledger",
        "/v1/admin/ledger/overview",
        (value) => setLedgerOverview(value as LedgerOverview),
      ],
      ["billing", "/v1/admin/billing/status", (value) => setBilling(value as BillingStatus)],
      [
        "routing",
        "/v1/admin/ai/routing",
        (value) => setAiRoute((value as { route: { mode: string; providerId?: string } }).route),
      ],
      [
        "leads",
        "/v1/admin/leads?limit=100",
        (value) => setLeads((value as { leads: LeadView[] }).leads),
      ],
      ["smtp", "/v1/admin/email/status", (value) => setSmtp(value as SmtpStatusView)],
    ];
    const results = await Promise.allSettled(
      jobs.map(async ([name, path]) => {
        const value = await api<unknown>(path);
        return { name, value };
      }),
    );
    const nextErrors: Record<string, string> = {};
    results.forEach((result, index) => {
      if (result.status === "fulfilled") {
        jobs[index][2]((result.value as { value: unknown }).value);
      } else {
        const cause = result.reason as Error;
        nextErrors[jobs[index][0]] = cause.message;
      }
    });
    const forbidden = Object.values(nextErrors).some((message) =>
      /forbidden|401|403|admin key/i.test(message),
    );
    if (forbidden) {
      sessionStorage.removeItem("keres.operator.key");
      setAuthError("Your admin session was rejected. Unlock again.");
      setUnlocked(false);
    }
    setErrors(nextErrors);
    setLoading(false);
  }

  useEffect(() => {
    if (cleanOperatorKey(key)) {
      void unlock();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (unlocked) void loadAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [unlocked]);

  const kpis = useMemo(() => {
    const paying = orgs.filter((org) => org.billing.status === "active").length;
    const agencies = orgs.filter((org) => org.billing.sku === "plan_agency").length;
    const mrrCents = orgs.reduce(
      (sum, org) =>
        sum +
        (org.billing.status === "active"
          ? org.billing.sku === "plan_agency"
            ? 14900
            : org.billing.sku === "plan_pro"
              ? 2900
              : 0
          : 0),
      0,
    );
    const credits = orgs.reduce((sum, org) => sum + org.wallet.balanceCredits, 0);
    const workspaces = orgs.reduce((sum, org) => sum + org.workspaces.length, 0);
    const suspended = accounts.filter((account) => account.suspended).length;
    const adminActions = audit.filter(
      (event) =>
        event.action.startsWith("org.") ||
        event.action.startsWith("vault.") ||
        event.action.startsWith("ai."),
    ).length;
    return { paying, agencies, mrrCents, credits, workspaces, suspended, adminActions };
  }, [orgs, accounts, audit]);

  async function grantPlan() {
    if (!selectedOrg) return;
    const days = Math.max(0, Math.floor(Number(grantDays) || 0));
    if (!confirm(`Grant ${grantSku} to ${selectedOrg.name} for ${days || "no"} days?`)) return;
    try {
      await api(`/v1/admin/orgs/${encodeURIComponent(selectedOrg.orgId)}/plan`, {
        method: "POST",
        body: JSON.stringify({ sku: grantSku, days }),
      });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        orgs: cause instanceof Error ? cause.message : "Grant failed.",
      }));
    }
  }

  async function addCredits() {
    if (!selectedOrg) return;
    try {
      await api(`/v1/admin/orgs/${encodeURIComponent(selectedOrg.orgId)}/credits`, {
        method: "POST",
        body: JSON.stringify({ credits: Number(creditAmount), reason: creditReason }),
      });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        orgs: cause instanceof Error ? cause.message : "Credit grant failed.",
      }));
    }
  }

  async function selectAccount(accountId: string) {
    setSelectedAccountId(accountId);
    setAccountDetail(null);
    try {
      setAccountDetail(
        await api<AdminAccountDetail>(`/v1/admin/accounts/${encodeURIComponent(accountId)}`),
      );
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        accounts: cause instanceof Error ? cause.message : "Could not load the account.",
      }));
    }
  }

  async function accountAction(accountId: string, action: "suspend" | "unsuspend" | "delete") {
    if (
      action === "delete" &&
      !confirm("Delete this account and all its service data? This cannot be undone.")
    ) {
      return;
    }
    if (action === "suspend") {
      const reason = prompt("Suspension reason (required for the audit trail)")?.trim();
      if (!reason) return;
      const message = prompt("Message the user will see in the app (optional)")?.trim() ?? "";
      setActionBusy(accountId);
      try {
        await api(`/v1/admin/accounts/${encodeURIComponent(accountId)}/suspend`, {
          method: "POST",
          body: JSON.stringify({ reason, message }),
        });
        await selectAccount(accountId);
        await loadAll();
      } catch (cause) {
        setErrors((current) => ({
          ...current,
          accounts: cause instanceof Error ? cause.message : "Suspend failed.",
        }));
      } finally {
        setActionBusy("");
      }
      return;
    }
    setActionBusy(accountId);
    try {
      await api(
        action === "delete"
          ? `/v1/admin/accounts/${encodeURIComponent(accountId)}`
          : `/v1/admin/accounts/${encodeURIComponent(accountId)}/unsuspend`,
        { method: action === "delete" ? "DELETE" : "POST" },
      );
      if (action === "delete") {
        setAccountDetail(null);
        setSelectedAccountId("");
      } else {
        await selectAccount(accountId);
      }
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        accounts: cause instanceof Error ? cause.message : "Account action failed.",
      }));
    } finally {
      setActionBusy("");
    }
  }

  async function revokeAdminDevice(accountId: string, deviceId: string) {
    if (!confirm("Revoke this device?")) return;
    setActionBusy(deviceId);
    try {
      await api(
        `/v1/devices?account_id=${encodeURIComponent(accountId)}&device_id=${encodeURIComponent(deviceId)}`,
        { method: "DELETE" },
      );
      await selectAccount(accountId);
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        accounts: cause instanceof Error ? cause.message : "Revoke failed.",
      }));
    } finally {
      setActionBusy("");
    }
  }

  async function setOrgFree() {
    if (!selectedOrg) return;
    if (!confirm(`Set ${selectedOrg.name} back to Free?`)) return;
    try {
      await api(`/v1/admin/orgs/${encodeURIComponent(selectedOrg.orgId)}/plan`, {
        method: "POST",
        body: JSON.stringify({ sku: "plan_free", days: 0 }),
      });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        orgs: cause instanceof Error ? cause.message : "Could not set Free.",
      }));
    }
  }

  async function reconcileCredits() {
    if (!selectedOrg) return;
    try {
      const preview = await api<{
        reconciliation: {
          walletBefore: { balanceCredits: number };
          walletAfter: { balanceCredits: number };
          keepSourceRef: string | null;
          revoke: Array<{ sourceRef: string; creditsRemaining: number }>;
        };
      }>(`/v1/admin/orgs/${encodeURIComponent(selectedOrg.orgId)}/credits/reconcile`);
      const adjustment = preview.reconciliation;
      const detail =
        adjustment.revoke.length === 0
          ? "No duplicate plan lots were found."
          : `Keep ${adjustment.keepSourceRef ?? "the newest plan"}.\n\n` +
            adjustment.revoke
              .map(
                (lot) => `Revoke ${lot.sourceRef} (${lot.creditsRemaining.toLocaleString()} left)`,
              )
              .join("\n") +
            `\n\nBalance: ${adjustment.walletBefore.balanceCredits.toLocaleString()} -> ${adjustment.walletAfter.balanceCredits.toLocaleString()}`;
      if (!confirm(`${detail}\n\nApply this adjustment?`)) return;
      await api(`/v1/admin/orgs/${encodeURIComponent(selectedOrg.orgId)}/credits/reconcile`, {
        method: "POST",
        body: JSON.stringify({}),
      });
      await loadAll();
      alert(
        `Credits reconciled. Balance is now ${adjustment.walletAfter.balanceCredits.toLocaleString()}.`,
      );
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        orgs: cause instanceof Error ? cause.message : "Credit reconciliation failed.",
      }));
    }
  }

  async function createAdminWorkspace() {
    if (!selectedOrg) return;
    const name = prompt("Workspace name")?.trim();
    if (!name) return;
    try {
      await api(`/v1/admin/orgs/${encodeURIComponent(selectedOrg.orgId)}/workspaces`, {
        method: "POST",
        body: JSON.stringify({ name }),
      });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        orgs: cause instanceof Error ? cause.message : "Could not create workspace.",
      }));
    }
  }

  async function publishBroadcast() {
    if (!broadcastDraft.title.trim() || !broadcastDraft.body.trim()) return;
    try {
      await api("/v1/admin/notifications", {
        method: "POST",
        body: JSON.stringify({
          title: broadcastDraft.title,
          body: broadcastDraft.body,
          priority: broadcastDraft.priority,
          audiences: broadcastDraft.audience === "all" ? [] : [broadcastDraft.audience],
          link: broadcastDraft.link,
          confirmBroadAudience: broadcastDraft.audience === "all",
        }),
      });
      setBroadcastDraft({ title: "", body: "", priority: "normal", audience: "all", link: "" });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        announcements: cause instanceof Error ? cause.message : "Could not publish.",
      }));
    }
  }

  async function deleteBroadcast(id: string) {
    if (!confirm("Delete this announcement?")) return;
    try {
      await api(`/v1/admin/notifications/${encodeURIComponent(id)}`, { method: "DELETE" });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        announcements: cause instanceof Error ? cause.message : "Could not delete.",
      }));
    }
  }

  async function installAction(installId: string, action: "suspend" | "unsuspend" | "delete") {
    if (action === "delete" && !confirm("Delete this install record and its history?")) return;
    setActionBusy(installId);
    try {
      await api(
        action === "delete"
          ? `/v1/admin/installs/${encodeURIComponent(installId)}`
          : `/v1/admin/installs/${encodeURIComponent(installId)}/${action}`,
        { method: action === "delete" ? "DELETE" : "POST" },
      );
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        installs: cause instanceof Error ? cause.message : "Install action failed.",
      }));
    } finally {
      setActionBusy("");
    }
  }

  async function reorderProviders(from: number, to: number) {
    if (to < 0 || to >= providers.length) return;
    const next = [...providers];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    setProviders(next);
    try {
      await api("/v1/admin/ai/providers/order", {
        method: "PUT",
        body: JSON.stringify({ ids: next.map((provider) => provider.providerId) }),
      });
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        ai: cause instanceof Error ? cause.message : "Could not reorder providers.",
      }));
    }
  }

  async function saveProvider() {
    if (!providerDraft.label.trim() || !providerDraft.baseUrl.trim()) return;
    setProviderBusy(true);
    let keepDraft: ProviderDraft | null = null;
    try {
      if (providerDraft.id) {
        await api(`/v1/admin/ai/providers/${encodeURIComponent(providerDraft.id)}`, {
          method: "PUT",
          body: JSON.stringify({
            label: providerDraft.label,
            baseUrl: providerDraft.baseUrl,
            model: providerDraft.model,
            enabled: providerDraft.enabled,
            supportsZdr: providerDraft.supportsZdr,
            apiKey: providerDraft.apiKey || undefined,
          }),
        });
      } else {
        const result = await api<{ provider: ProviderView; models: Array<{ id: string }> }>(
          "/v1/admin/ai/providers",
          {
            method: "POST",
            body: JSON.stringify({
              label: providerDraft.label,
              baseUrl: providerDraft.baseUrl,
              apiKey: providerDraft.apiKey,
              enabled: providerDraft.enabled,
              supportsZdr: providerDraft.supportsZdr,
            }),
          },
        );
        const firstModel = result.models[0]?.id ?? "";
        if (firstModel) {
          await api(`/v1/admin/ai/providers/${encodeURIComponent(result.provider.providerId)}`, {
            method: "PUT",
            body: JSON.stringify({ model: firstModel }),
          });
        }
        keepDraft = {
          id: result.provider.providerId,
          label: result.provider.label,
          baseUrl: result.provider.baseUrl,
          apiKey: "",
          model: firstModel,
          enabled: result.provider.enabled,
          supportsZdr: result.provider.supportsZdr,
          models: result.models,
        };
      }
      setProviderDraft(keepDraft ?? EMPTY_PROVIDER);
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        ai: cause instanceof Error ? cause.message : "Provider save failed.",
      }));
    } finally {
      setProviderBusy(false);
    }
  }

  async function refreshModels(provider: ProviderView) {
    try {
      const result = await api<{ models: Array<{ id: string }> }>(
        `/v1/admin/ai/providers/${encodeURIComponent(provider.providerId)}/models`,
        { method: "POST" },
      );
      setProviderDraft({
        id: provider.providerId,
        label: provider.label,
        baseUrl: provider.baseUrl,
        apiKey: "",
        model: result.models[0]?.id ?? provider.model,
        enabled: provider.enabled,
        supportsZdr: provider.supportsZdr,
        models: result.models,
      });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        ai: cause instanceof Error ? cause.message : "Model discovery failed.",
      }));
    }
  }

  async function testProvider(providerId: string) {
    try {
      const result = await api<{ ok: boolean; message: string }>(
        `/v1/admin/ai/providers/${encodeURIComponent(providerId)}/test`,
        { method: "POST" },
      );
      alert(result.message);
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        ai: cause instanceof Error ? cause.message : "Provider test failed.",
      }));
    }
  }

  async function deleteProvider(providerId: string) {
    if (!confirm(`Delete AI provider ${providerId}?`)) return;
    try {
      await api(`/v1/admin/ai/providers/${encodeURIComponent(providerId)}`, { method: "DELETE" });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        ai: cause instanceof Error ? cause.message : "Could not delete provider.",
      }));
    }
  }

  async function saveAiRoute(mode: string, providerId?: string) {
    try {
      const result = await api<{ route: { mode: string; providerId?: string } }>(
        "/v1/admin/ai/routing",
        { method: "PUT", body: JSON.stringify({ mode, providerId }) },
      );
      setAiRoute(result.route);
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        ai: cause instanceof Error ? cause.message : "Could not save AI routing.",
      }));
    }
  }

  function chooseVaultKey(keyId: string) {
    const entry = catalog.find((item) => item.keyId === keyId);
    setVaultDraft({
      keyId,
      label: entry?.label ?? "",
      value: "",
    });
  }

  async function saveVault() {
    if (!vaultDraft.keyId || !vaultDraft.value) return;
    const entry = catalog.find((item) => item.keyId === vaultDraft.keyId);
    try {
      await api(`/v1/admin/vault/${encodeURIComponent(vaultDraft.keyId)}`, {
        method: "PUT",
        body: JSON.stringify({
          value: vaultDraft.value,
          environment: entry?.environment ?? "production",
          provider: entry?.provider ?? "",
          label: vaultDraft.label || entry?.label || vaultDraft.keyId,
        }),
      });
      setVaultDraft({ keyId: "", label: "", value: "" });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        vault: cause instanceof Error ? cause.message : "Secret save failed.",
      }));
    }
  }

  async function changeLeadStatus(requestId: string, status: LeadView["status"]) {
    try {
      await api(`/v1/admin/leads/${encodeURIComponent(requestId)}`, {
        method: "PATCH",
        body: JSON.stringify({ status }),
      });
      setLeads((current) =>
        current.map((lead) => (lead.requestId === requestId ? { ...lead, status } : lead)),
      );
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        leads: cause instanceof Error ? cause.message : "Could not update the request.",
      }));
    }
  }

  async function applySmtp() {
    setEmailBusy("apply");
    try {
      const result = await api<{ ok: boolean; message: string; status: SmtpStatusView }>(
        "/v1/admin/email/apply",
        { method: "POST" },
      );
      setSmtp(result.status);
      setErrors((current) => ({ ...current, smtp: "" }));
      alert(result.message);
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        smtp: cause instanceof Error ? cause.message : "Could not apply SMTP.",
      }));
    } finally {
      setEmailBusy("");
    }
  }

  async function testLeadEmail() {
    setEmailBusy("test");
    try {
      const result = await api<{ ok: boolean; message: string }>("/v1/admin/email/test", {
        method: "POST",
      });
      alert(result.message);
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        smtp: cause instanceof Error ? cause.message : "Could not send the test alert.",
      }));
    } finally {
      setEmailBusy("");
    }
  }

  async function testVaultKey(keyId: string) {
    try {
      const result = await api<{ ok: boolean; message: string }>(
        `/v1/admin/vault/${encodeURIComponent(keyId)}/test`,
        { method: "POST" },
      );
      alert(result.message);
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        vault: cause instanceof Error ? cause.message : "Secret test failed.",
      }));
    }
  }

  async function deleteVaultKey(keyId: string) {
    if (!confirm(`Delete secret ${keyId}?`)) return;
    try {
      await api(`/v1/admin/vault/${encodeURIComponent(keyId)}`, { method: "DELETE" });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        vault: cause instanceof Error ? cause.message : "Could not delete secret.",
      }));
    }
  }

  async function setBillingMode(mode: "sandbox" | "live") {
    if (mode === "live" && !confirm("Switch billing to LIVE? Real cards will be charged.")) return;
    try {
      await api("/v1/admin/vault/FREEMIUS_SANDBOX", {
        method: "PUT",
        body: JSON.stringify({
          value: mode === "live" ? "false" : "true",
          environment: "production",
          provider: "freemius",
          label: "Billing environment",
        }),
      });
      await loadAll();
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        billing: cause instanceof Error ? cause.message : "Could not switch billing mode.",
      }));
    }
  }

  async function testBilling() {
    try {
      const result = await api<{
        url: string;
        mode: string;
        sandboxTokenPresent: boolean;
        sandboxContextPresent: boolean;
      }>("/v1/admin/billing/checkout-test", {
        method: "POST",
        body: JSON.stringify({ sku: "plan_pro" }),
      });
      alert(
        `Mode: ${result.mode}\nSandbox token: ${result.sandboxTokenPresent}\nContext: ${result.sandboxContextPresent}\n\nOpening checkout. Use 4242 4242 4242 4242.`,
      );
      window.open(result.url, "_blank", "noopener,noreferrer");
    } catch (cause) {
      setErrors((current) => ({
        ...current,
        billing: cause instanceof Error ? cause.message : "Billing self-test failed.",
      }));
    }
  }

  if (!unlocked) {
    return (
      <div className="operator-shell">
        <div className="mobile-card" style={{ maxWidth: 460, margin: "10vh auto" }}>
          <p className="kicker">Keres Admin</p>
          <h1 className="mobile-title" style={{ marginTop: 6 }}>
            Keres Admin
          </h1>
          <p className="mobile-sub">Enter the admin key. It stays in this tab only.</p>
          <input
            className="operator-input"
            type="password"
            value={key}
            autoComplete="off"
            placeholder="Admin key"
            onChange={(event) => setKey(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void unlock();
            }}
          />
          {authError ? <p className="operator-error">{authError}</p> : null}
          <button
            className="btn primary"
            style={{ marginTop: 12, width: "100%" }}
            onClick={() => void unlock()}
            disabled={!cleanOperatorKey(key) || verifying}
          >
            {verifying ? "Checking key…" : "Unlock dashboard"}
          </button>
        </div>
      </div>
    );
  }

  const error = Object.values(errors)[0] ?? "";

  return (
    <div className="operator-shell">
      <header className="operator-head">
        <div>
          <p className="kicker">Keres Admin</p>
          <h1 className="mobile-title">Keres Admin</h1>
          <p className="mobile-sub">Organizations, workspaces, revenue, AI, secrets, and audit.</p>
        </div>
        <div className="operator-head-actions">
          <span className={`badge ${billing?.mode === "sandbox" ? "amber" : "green"}`}>
            {billing?.mode ?? "billing"}
          </span>
          <button className="btn ghost sm" onClick={() => void loadAll()} disabled={loading}>
            <RefreshCw size={14} className={loading ? "spin" : ""} /> Refresh
          </button>
          <button
            className="btn ghost sm"
            onClick={() => {
              sessionStorage.removeItem("keres.operator.key");
              setKey("");
              setUnlocked(false);
              setAuthError("");
            }}
          >
            Lock
          </button>
        </div>
      </header>

      {authError ? <p className="operator-error">{authError}</p> : null}
      {error ? <p className="operator-error">{error}</p> : null}

      <div className="seg operator-tabs">
        {(
          [
            ["overview", "Overview"],
            ["organizations", "Organizations"],
            ["ledger", "Credit Ledger"],
            ["accounts", "Accounts"],
            ["installs", "Installs"],
            ["announcements", "Announcements"],
            ["ai", "AI"],
            ["vault", "Vault"],
            ["leads", "Build requests"],
            ["audit", "Audit"],
            ["billing", "Billing"],
          ] as Array<[Tab, string]>
        ).map(([id, label]) => (
          <button key={id} className={tab === id ? "active" : ""} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>

      {tab === "overview" ? (
        <OverviewTab
          orgs={orgs}
          accounts={accounts}
          audit={audit}
          kpis={kpis}
          loading={loading}
          error={errors.orgs}
          onSelectOrg={(org) => {
            setSelectedOrg(org);
            setTab("organizations");
          }}
          onTestBilling={() => void testBilling()}
          billing={billing}
        />
      ) : null}

      {tab === "organizations" ? (
        <OrganizationsTab
          orgs={orgs}
          selected={selectedOrg}
          loading={loading}
          error={errors.orgs}
          onSelect={setSelectedOrg}
          grantSku={grantSku}
          setGrantSku={setGrantSku}
          grantDays={grantDays}
          setGrantDays={setGrantDays}
          creditAmount={creditAmount}
          setCreditAmount={setCreditAmount}
          creditReason={creditReason}
          setCreditReason={setCreditReason}
          onGrant={() => void grantPlan()}
          onCredits={() => void addCredits()}
          onReconcile={() => void reconcileCredits()}
          onFree={() => void setOrgFree()}
          onWorkspace={() => void createAdminWorkspace()}
        />
      ) : null}

      {tab === "ledger" ? (
        <LedgerTab
          overview={ledgerOverview}
          orgs={orgs}
          orgId={ledgerOrgId}
          orgLedger={orgLedger}
          loading={ledgerLoading}
          error={ledgerError || errors.ledger}
          onOrg={setLedgerOrgId}
          onLoad={() => void loadOrgLedger(ledgerOrgId)}
        />
      ) : null}
      {tab === "accounts" ? (
        <AccountsTab
          accounts={accounts}
          loading={loading}
          error={errors.accounts}
          selectedId={selectedAccountId}
          detail={accountDetail}
          busy={actionBusy}
          onSelect={(id) => void selectAccount(id)}
          onAction={(id, action) => void accountAction(id, action)}
          onRevoke={(accountId, deviceId) => void revokeAdminDevice(accountId, deviceId)}
        />
      ) : null}

      {tab === "installs" ? (
        <InstallsTab
          installs={installs}
          loading={loading}
          error={errors.installs}
          busy={actionBusy}
          onAction={(id, action) => void installAction(id, action)}
        />
      ) : null}

      {tab === "announcements" ? (
        <AnnouncementsTab
          broadcasts={broadcasts}
          draft={broadcastDraft}
          setDraft={setBroadcastDraft}
          loading={loading}
          error={errors.announcements}
          onPublish={() => void publishBroadcast()}
          onDelete={(id) => void deleteBroadcast(id)}
        />
      ) : null}

      {tab === "ai" ? (
        <AiTab
          providers={providers}
          route={aiRoute}
          draft={providerDraft}
          setDraft={setProviderDraft}
          busy={providerBusy}
          loading={loading}
          error={errors.ai}
          onSave={() => void saveProvider()}
          onTest={(id) => void testProvider(id)}
          onDelete={(id) => void deleteProvider(id)}
          onRefreshModels={(provider) => void refreshModels(provider)}
          onMove={(from, to) => void reorderProviders(from, to)}
          onRoute={(mode, providerId) => void saveAiRoute(mode, providerId)}
        />
      ) : null}

      {tab === "vault" ? (
        <VaultTab
          vault={vault}
          catalog={catalog}
          draft={vaultDraft}
          loading={loading}
          error={errors.vault}
          onChoose={chooseVaultKey}
          setDraft={setVaultDraft}
          onSave={() => void saveVault()}
          onTest={(id) => void testVaultKey(id)}
          onDelete={(id) => void deleteVaultKey(id)}
          smtp={smtp}
          emailBusy={emailBusy}
          smtpError={errors.smtp}
          onApplySmtp={() => void applySmtp()}
          onTestEmail={() => void testLeadEmail()}
        />
      ) : null}

      {tab === "leads" ? (
        <LeadsTab
          leads={leads}
          loading={loading}
          error={errors.leads}
          onStatus={(id, status) => void changeLeadStatus(id, status)}
        />
      ) : null}

      {tab === "audit" ? (
        <AuditTab audit={audit} kpis={kpis} loading={loading} error={errors.audit} />
      ) : null}

      {tab === "billing" ? (
        <BillingTab
          billing={billing}
          loading={loading}
          error={errors.billing}
          onTest={() => void testBilling()}
          onMode={(mode) => void setBillingMode(mode)}
        />
      ) : null}
    </div>
  );
}

function PanelError({ message }: { message: string }) {
  return <p className="operator-error">{message}</p>;
}

function Skeleton({ rows = 4 }: { rows?: number }) {
  return (
    <div className="operator-stack" aria-label="Loading">
      {Array.from({ length: rows }).map((_, index) => (
        <div key={index} className="operator-skeleton" />
      ))}
    </div>
  );
}

function OverviewTab({
  orgs,
  accounts,
  audit,
  kpis,
  loading,
  error,
  billing,
  onSelectOrg,
  onTestBilling,
}: {
  orgs: OrgView[];
  accounts: AccountView[];
  audit: AuditView[];
  kpis: {
    paying: number;
    agencies: number;
    mrrCents: number;
    credits: number;
    workspaces: number;
    suspended: number;
    adminActions: number;
  };
  loading: boolean;
  error?: string;
  billing: BillingStatus | null;
  onSelectOrg: (org: OrgView) => void;
  onTestBilling: () => void;
}) {
  if (loading && orgs.length === 0) return <Skeleton rows={5} />;
  return (
    <>
      {error ? <PanelError message={error} /> : null}
      <div className="operator-kpis">
        <Kpi
          icon={Building2}
          label="Organizations"
          value={orgs.length}
          detail={`${kpis.paying} paying · ${kpis.agencies} agency`}
        />
        <Kpi
          icon={Users}
          label="Accounts"
          value={accounts.length}
          detail={`${kpis.suspended} suspended`}
        />
        <Kpi
          icon={Activity}
          label="Workspaces"
          value={kpis.workspaces}
          detail="across all organizations"
        />
        <Kpi
          icon={CreditCard}
          label="MRR"
          value={`$${(kpis.mrrCents / 100).toFixed(0)}`}
          detail="active plans"
        />
        <Kpi
          icon={KeyRound}
          label="Credits available"
          value={kpis.credits.toLocaleString()}
          detail={`${kpis.adminActions} recent admin actions`}
        />
      </div>
      <div className="operator-grid">
        <section className="operator-panel">
          <h2>Recent organizations</h2>
          {loading && orgs.length === 0 ? (
            <Skeleton />
          ) : (
            <table className="operator-table">
              <thead>
                <tr>
                  <th>Organization</th>
                  <th>Plan</th>
                  <th>Credits</th>
                  <th>Workspaces</th>
                </tr>
              </thead>
              <tbody>
                {orgs.slice(0, 8).map((org) => (
                  <tr key={org.orgId} onClick={() => onSelectOrg(org)}>
                    <td>
                      <strong>{org.name}</strong>
                      <br />
                      <span className="operator-muted">{org.orgId}</span>
                    </td>
                    <td>
                      <span className="badge">{org.billing.sku.replace("plan_", "")}</span>
                    </td>
                    <td>{org.wallet.balanceCredits.toLocaleString()}</td>
                    <td>
                      {org.workspaces.length} / {org.billing.workspaceLimit}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
        <section className="operator-panel">
          <h2>Billing mode</h2>
          {billing ? (
            <div className="operator-stack">
              <p className={`badge ${billing.mode === "sandbox" ? "amber" : "green"}`}>
                {billing.mode}
              </p>
              <p className="operator-muted">
                Product {billing.productConfigured ? "configured" : "missing"} · Plans{" "}
                {billing.plansConfigured ? "configured" : "missing"} · Secret{" "}
                {billing.secretConfigured ? "present" : "missing"} · Public key{" "}
                {billing.publicKeyConfigured ? "present" : "missing"}
              </p>
              {billing.missing.length ? (
                <p className="operator-error">Missing: {billing.missing.join(", ")}</p>
              ) : null}
              <button className="btn primary sm" onClick={onTestBilling}>
                Test sandbox checkout
              </button>
            </div>
          ) : (
            <Skeleton rows={2} />
          )}
        </section>
      </div>
      <section className="operator-panel" style={{ marginTop: 14 }}>
        <h2>Recent admin activity</h2>
        {audit.length === 0 ? (
          <p className="operator-muted">No admin actions yet.</p>
        ) : (
          <table className="operator-table">
            <thead>
              <tr>
                <th>When</th>
                <th>Action</th>
                <th>Actor</th>
                <th>Target</th>
              </tr>
            </thead>
            <tbody>
              {audit.slice(0, 6).map((event) => (
                <tr key={event.eventId}>
                  <td>{moneyDate(event.atMs)}</td>
                  <td>
                    <strong>{event.action}</strong>
                  </td>
                  <td>{event.actor}</td>
                  <td>{event.target || "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </>
  );
}

function creditMoney(credits: number): string {
  const dollars = Math.max(0, credits) * 0.001;
  return dollars >= 1 ? `$${dollars.toFixed(2)}` : `${(dollars * 100).toFixed(1)}c`;
}

function phaseSummary(breakdown: Record<string, unknown>): string {
  const boot = Number(breakdown.bootSeconds) || 0;
  const active = Number(breakdown.activeSeconds) || 0;
  const teardown = Number(breakdown.teardownSeconds) || 0;
  if (!boot && !active && !teardown) return "-";
  return `${boot}s boot / ${active}s active / ${teardown}s teardown`;
}

function n(value: unknown): number {
  return Number(value) || 0;
}

function LedgerTab({
  overview,
  orgs,
  orgId,
  orgLedger,
  loading,
  error,
  onOrg,
  onLoad,
}: {
  overview: LedgerOverview | null;
  orgs: OrgView[];
  orgId: string;
  orgLedger: OrgLedgerView | null;
  loading: boolean;
  error?: string;
  onOrg: (id: string) => void;
  onLoad: () => void;
}) {
  const totals = overview?.totals;
  const drift =
    (totals?.lotDriftOrgs ?? 0) + (totals?.holdDriftOrgs ?? 0) + (totals?.ledgerDriftOrgs ?? 0);
  return (
    <div className="operator-stack">
      {error ? <PanelError message={error} /> : null}
      <div className="operator-kpis">
        <Kpi
          icon={CreditCard}
          label="Wallet balance"
          value={creditMoney(totals?.balanceCredits ?? 0)}
          detail={`${(totals?.balanceCredits ?? 0).toLocaleString()} credits`}
        />
        <Kpi
          icon={Activity}
          label="Active lots"
          value={creditMoney(totals?.activeLotCredits ?? 0)}
          detail={`${(totals?.activeLotCredits ?? 0).toLocaleString()} credits`}
        />
        <Kpi
          icon={ShieldCheck}
          label="Reserved"
          value={creditMoney(totals?.reservedCredits ?? 0)}
          detail={`${totals?.activeHoldCredits ?? 0} active hold credits`}
        />
        <Kpi
          icon={CreditCard}
          label="Ledger balance"
          value={creditMoney(totals?.ledgerBalance ?? 0)}
          detail={`${totals?.organizations ?? 0} organizations`}
        />
        <Kpi
          icon={ShieldCheck}
          label="Health"
          value={drift === 0 ? "Balanced" : `${drift} drift`}
          detail={drift === 0 ? "All invariants hold" : "Review the organizations below"}
        />
      </div>

      <section className="operator-panel">
        <div className="operator-row-actions" style={{ justifyContent: "space-between" }}>
          <h2>Organization ledger</h2>
          <div className="operator-row-actions">
            <select value={orgId} onChange={(event) => onOrg(event.target.value)}>
              <option value="">Choose an organization</option>
              {orgs.map((org) => (
                <option key={org.orgId} value={org.orgId}>
                  {org.name}
                </option>
              ))}
            </select>
            <button className="btn primary sm" onClick={onLoad} disabled={!orgId || loading}>
              {loading ? "Loading…" : "Load audit"}
            </button>
          </div>
        </div>
        {orgLedger ? (
          <>
            <div className="operator-kpis operator-kpis-small">
              <Kpi
                icon={CreditCard}
                label="Wallet"
                value={creditMoney(orgLedger.wallet.balanceCredits)}
                detail={`${orgLedger.wallet.balanceCredits.toLocaleString()} credits`}
              />
              <Kpi
                icon={ShieldCheck}
                label="Reserved"
                value={creditMoney(orgLedger.wallet.reservedCredits)}
                detail="active holds"
              />
              <Kpi
                icon={Activity}
                label="Lots"
                value={orgLedger.lots.length}
                detail={`${n(orgLedger.invariants?.active_lot_credits)} active credits`}
              />
              <Kpi
                icon={ShieldCheck}
                label="Holds"
                value={orgLedger.holds.length}
                detail={`${n(orgLedger.invariants?.active_hold_credits)} active credits`}
              />
              <Kpi
                icon={CreditCard}
                label="Ledger"
                value={orgLedger.ledger.length}
                detail={`${creditMoney(n(orgLedger.invariants?.ledger_balance))} reconciled`}
              />
            </div>
            {orgLedger.invariants ? (
              <p
                className={
                  n(orgLedger.invariants.lot_drift) ||
                  n(orgLedger.invariants.hold_drift) ||
                  n(orgLedger.invariants.ledger_drift)
                    ? "operator-error"
                    : "operator-muted"
                }
              >
                Lots drift {n(orgLedger.invariants.lot_drift)} · Holds drift{" "}
                {n(orgLedger.invariants.hold_drift)} · Ledger drift{" "}
                {n(orgLedger.invariants.ledger_drift)}
              </p>
            ) : null}

            <h3>Lots</h3>
            <table className="operator-table">
              <thead>
                <tr>
                  <th>Source</th>
                  <th>Reference</th>
                  <th>Total</th>
                  <th>Remaining</th>
                  <th>Expires</th>
                  <th>Revoked</th>
                </tr>
              </thead>
              <tbody>
                {orgLedger.lots.map((lot) => (
                  <tr key={String(lot.lot_id)}>
                    <td>{String(lot.source_kind ?? "")}</td>
                    <td>
                      <code>{String(lot.source_ref ?? "")}</code>
                    </td>
                    <td>{creditMoney(n(lot.credits_total))}</td>
                    <td>{creditMoney(n(lot.credits_remaining))}</td>
                    <td>{n(lot.expires_at_ms) ? moneyDate(n(lot.expires_at_ms)) : "never"}</td>
                    <td>{n(lot.revoked_at_ms) ? moneyDate(n(lot.revoked_at_ms)) : "-"}</td>
                  </tr>
                ))}
              </tbody>
            </table>

            <h3>Holds</h3>
            <table className="operator-table">
              <thead>
                <tr>
                  <th>Run</th>
                  <th>Workspace</th>
                  <th>Credits</th>
                  <th>Status</th>
                  <th>Created</th>
                  <th>Expires</th>
                </tr>
              </thead>
              <tbody>
                {orgLedger.holds.map((hold) => (
                  <tr key={String(hold.hold_id)}>
                    <td>
                      <code>{String(hold.run_id ?? "")}</code>
                    </td>
                    <td>
                      <code>{String(hold.workspace_id ?? "")}</code>
                    </td>
                    <td>{creditMoney(n(hold.credits))}</td>
                    <td>{String(hold.status ?? "")}</td>
                    <td>{moneyDate(Date.parse(String(hold.created_at ?? "")) || 0)}</td>
                    <td>{moneyDate(Date.parse(String(hold.expires_at ?? "")) || 0)}</td>
                  </tr>
                ))}
              </tbody>
            </table>

            <h3>Ledger</h3>
            <table className="operator-table">
              <thead>
                <tr>
                  <th>When</th>
                  <th>Kind</th>
                  <th>Amount</th>
                  <th>Balance</th>
                  <th>Run</th>
                  <th>Phases</th>
                  <th>Actor / reason</th>
                  <th>Links</th>
                </tr>
              </thead>
              <tbody>
                {orgLedger.ledger.map((entry) => (
                  <tr key={entry.entryId}>
                    <td>{moneyDate(Date.parse(entry.createdAt) || 0)}</td>
                    <td>
                      <strong>{entry.kind}</strong>
                    </td>
                    <td>{creditMoney(entry.credits)}</td>
                    <td>{creditMoney(entry.balanceAfter)}</td>
                    <td>
                      <code>{entry.runId || "-"}</code>
                    </td>
                    <td>{phaseSummary(entry.breakdown)}</td>
                    <td>
                      {entry.actorType}
                      {entry.actorId ? ` / ${entry.actorId}` : ""}
                      {entry.reason ? ` · ${entry.reason}` : ""}
                    </td>
                    <td>
                      <code>
                        {entry.holdId || entry.jobId || entry.sessionId || entry.lotId || "-"}
                      </code>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>

            <p className="operator-muted">
              Cloud: {orgLedger.jobs.length} jobs · {orgLedger.sessions.length} sessions ·{" "}
              {orgLedger.usage.length} usage rows. Provider cost{" "}
              {creditMoney(
                orgLedger.ledger.reduce((sum, entry) => sum + entry.providerCostMicros / 1000, 0),
              )}{" "}
              · User charge{" "}
              {creditMoney(
                orgLedger.ledger.reduce((sum, entry) => sum + entry.retailCostMicros / 1000, 0),
              )}
              .
            </p>
          </>
        ) : (
          <p className="operator-muted">
            Choose an organization and load its full credit lifecycle.
          </p>
        )}
      </section>
    </div>
  );
}
function OrganizationsTab({
  orgs,
  selected,
  loading,
  error,
  onSelect,
  grantSku,
  setGrantSku,
  grantDays,
  setGrantDays,
  creditAmount,
  setCreditAmount,
  creditReason,
  setCreditReason,
  onGrant,
  onCredits,
  onReconcile,
  onFree,
  onWorkspace,
}: {
  orgs: OrgView[];
  selected: OrgView | null;
  loading: boolean;
  error?: string;
  onSelect: (org: OrgView) => void;
  grantSku: string;
  setGrantSku: (value: string) => void;
  grantDays: string;
  setGrantDays: (value: string) => void;
  creditAmount: string;
  setCreditAmount: (value: string) => void;
  creditReason: string;
  setCreditReason: (value: string) => void;
  onGrant: () => void;
  onCredits: () => void;
  onReconcile: () => void;
  onFree: () => void;
  onWorkspace: () => void;
}) {
  if (loading && orgs.length === 0) return <Skeleton rows={6} />;
  return (
    <div className="operator-grid operator-grid-wide">
      <section className="operator-panel">
        <h2>Organizations</h2>
        {error ? <PanelError message={error} /> : null}
        <table className="operator-table">
          <thead>
            <tr>
              <th>Name</th>
              <th>Plan</th>
              <th>Status</th>
              <th>Credits</th>
              <th>Members</th>
              <th>Workspaces</th>
            </tr>
          </thead>
          <tbody>
            {orgs.map((org) => (
              <tr
                key={org.orgId}
                className={selected?.orgId === org.orgId ? "selected" : ""}
                onClick={() => onSelect(org)}
              >
                <td>
                  <strong>{org.name}</strong>
                  <br />
                  <span className="operator-muted">{org.orgId}</span>
                </td>
                <td>{org.billing.sku.replace("plan_", "")}</td>
                <td>{org.billing.status}</td>
                <td>{org.wallet.balanceCredits.toLocaleString()}</td>
                <td>{org.memberCount}</td>
                <td>{org.workspaces.length}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
      <aside className="operator-panel">
        <h2>Manual access</h2>
        {selected ? (
          <div className="operator-stack">
            <strong>{selected.name}</strong>
            <span className="operator-muted">
              Plan ends {moneyDate(selected.billing.periodEndMs)}
            </span>
            <label className="operator-field">
              Plan
              <select value={grantSku} onChange={(event) => setGrantSku(event.target.value)}>
                <option value="plan_pro">Pro</option>
                <option value="plan_agency">Agency</option>
              </select>
            </label>
            <label className="operator-field">
              Days (0 = no expiry)
              <input
                value={grantDays}
                onChange={(event) => setGrantDays(event.target.value)}
                inputMode="numeric"
              />
            </label>
            <div className="operator-row-actions">
              <button className="btn primary sm" onClick={onGrant}>
                Grant plan
              </button>
              <button className="btn ghost sm" onClick={onFree}>
                Set Free
              </button>
            </div>
            <hr />
            <label className="operator-field">
              Credits
              <input
                value={creditAmount}
                onChange={(event) => setCreditAmount(event.target.value)}
                inputMode="numeric"
              />
            </label>
            <label className="operator-field">
              Reason
              <input
                value={creditReason}
                onChange={(event) => setCreditReason(event.target.value)}
              />
            </label>
            <div className="operator-row-actions">
              <button className="btn sm" onClick={onCredits}>
                Add credits
              </button>
              <button className="btn ghost sm" onClick={onReconcile}>
                Review plan credits
              </button>
            </div>
            <hr />
            <div className="operator-row-actions">
              <strong>Workspaces</strong>
              <button className="btn sm" onClick={onWorkspace}>
                Create workspace
              </button>
            </div>
            <span className="operator-muted">
              {selected.workspaces.length} / {selected.billing.workspaceLimit} used
            </span>
            {selected.workspaces.map((workspace) => (
              <div key={workspace.id} className="operator-row">
                <span>{workspace.name}</span>
                <span className="operator-muted">
                  {workspace.personal ? "personal" : "client"} · {workspace.status}
                </span>
              </div>
            ))}
          </div>
        ) : (
          <p className="operator-muted">Select an organization.</p>
        )}
      </aside>
    </div>
  );
}

function AccountsTab({
  accounts,
  loading,
  error,
  selectedId,
  detail,
  busy,
  onSelect,
  onAction,
  onRevoke,
}: {
  accounts: AccountView[];
  loading: boolean;
  error?: string;
  selectedId: string;
  detail: AdminAccountDetail | null;
  busy: string;
  onSelect: (id: string) => void;
  onAction: (id: string, action: "suspend" | "unsuspend" | "delete") => void;
  onRevoke: (accountId: string, deviceId: string) => void;
}) {
  if (loading && accounts.length === 0) return <Skeleton rows={6} />;
  return (
    <div className="operator-grid operator-grid-wide">
      <section className="operator-panel">
        <h2>Accounts</h2>
        {error ? <PanelError message={error} /> : null}
        <table className="operator-table">
          <thead>
            <tr>
              <th>Account</th>
              <th>Plan</th>
              <th>Status</th>
              <th>Devices</th>
              <th>Billing</th>
              <th>Last active</th>
            </tr>
          </thead>
          <tbody>
            {accounts.map((account) => (
              <tr
                key={account.id}
                className={selectedId === account.id ? "selected" : ""}
                onClick={() => onSelect(account.id)}
              >
                <td>
                  <strong>{account.displayLabel || account.id}</strong>
                  <br />
                  <span className="operator-muted">{account.id}</span>
                </td>
                <td>{account.plan}</td>
                <td>
                  {account.suspended ? (
                    <span className="badge red">suspended</span>
                  ) : (
                    <span className="badge green">active</span>
                  )}
                </td>
                <td>
                  {account.deviceActive}/{account.deviceTotal}
                </td>
                <td>{account.subscriptionStatus}</td>
                <td>
                  {account.lastActiveMs ? new Date(account.lastActiveMs).toLocaleDateString() : "-"}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
      <aside className="operator-panel">
        <h2>Account detail</h2>
        {!detail ? (
          <p className="operator-muted">
            Select an account to inspect plan, devices, anomalies, and audit.
          </p>
        ) : (
          <div className="operator-stack">
            <strong>{detail.account.displayLabel || detail.account.id}</strong>
            <span className="operator-muted">{detail.account.id}</span>
            <p>
              Plan: <strong>{detail.account.plan}</strong>
              {detail.account.proExpiresAtMs
                ? ` until ${moneyDate(detail.account.proExpiresAtMs)}`
                : ""}
            </p>
            <p className="operator-muted">
              Cloud: {detail.account.cloudPack || "none"} · {detail.account.cloudMachineCount || 0}{" "}
              machine(s) · {detail.account.cloudScheduleCount || 0} schedule(s)
            </p>
            {detail.account.suspended ? (
              <p className="operator-error">
                Suspended: {detail.account.suspendedReason || "no reason recorded"}
                {detail.account.suspendedMessage ? ` · ${detail.account.suspendedMessage}` : ""}
              </p>
            ) : null}
            {detail.anomalies.length > 0 ? (
              <div>
                <strong>Anomalies</strong>
                {detail.anomalies.map((item) => (
                  <p key={item.key} className="operator-muted">
                    {item.severity}: {item.message}
                  </p>
                ))}
              </div>
            ) : null}
            <div className="operator-row-actions">
              {detail.account.suspended ? (
                <button
                  className="btn sm"
                  onClick={() => onAction(detail.account.id, "unsuspend")}
                  disabled={busy === detail.account.id}
                >
                  Unsuspend
                </button>
              ) : (
                <button
                  className="btn sm"
                  onClick={() => onAction(detail.account.id, "suspend")}
                  disabled={busy === detail.account.id}
                >
                  Suspend
                </button>
              )}
              <button
                className="btn danger sm"
                onClick={() => onAction(detail.account.id, "delete")}
                disabled={busy === detail.account.id}
              >
                Delete account
              </button>
            </div>
            <hr />
            <strong>Devices ({detail.devices.length})</strong>
            {detail.devices.length === 0 ? <p className="operator-muted">No devices.</p> : null}
            {detail.devices.map((device) => (
              <div key={device.deviceId} className="operator-row">
                <div>
                  <strong>{device.name || device.deviceId}</strong>
                  <p className="operator-muted">
                    {device.platform} · {device.client || "unknown"} · {device.status} ·{" "}
                    {device.lastCountry || "unknown country"}
                  </p>
                  <p className="operator-muted">
                    seen {device.lastSeenMs ? moneyDate(device.lastSeenMs) : "never"} ·{" "}
                    {device.signInCount} sign-in(s)
                  </p>
                </div>
                {device.status !== "revoked" ? (
                  <button
                    className="btn ghost sm"
                    onClick={() => onRevoke(detail.account.id, device.deviceId)}
                    disabled={busy === device.deviceId}
                  >
                    Revoke
                  </button>
                ) : null}
              </div>
            ))}
            <hr />
            <strong>Audit</strong>
            {detail.audit.slice(0, 12).map((event, index) => (
              <p key={`${event.event}-${event.atMs}-${index}`} className="operator-muted">
                {moneyDate(event.atMs)} · {event.event}
                {event.deviceId ? ` · ${event.deviceId}` : ""}
              </p>
            ))}
          </div>
        )}
      </aside>
    </div>
  );
}

function InstallsTab({
  installs,
  loading,
  error,
  busy,
  onAction,
}: {
  installs: InstallView[];
  loading: boolean;
  error?: string;
  busy: string;
  onAction: (id: string, action: "suspend" | "unsuspend" | "delete") => void;
}) {
  if (loading && installs.length === 0) return <Skeleton rows={5} />;
  return (
    <section className="operator-panel">
      <h2>Anonymous installs</h2>
      {error ? <PanelError message={error} /> : null}
      <table className="operator-table">
        <thead>
          <tr>
            <th>Install</th>
            <th>Account</th>
            <th>Version</th>
            <th>OS</th>
            <th>Country</th>
            <th>Seen</th>
            <th>Status</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {installs.map((install) => (
            <tr key={install.installId}>
              <td>
                <code>{install.installId}</code>
              </td>
              <td>
                <span className="operator-muted">{install.accountId || "anonymous"}</span>
              </td>
              <td>{install.appVersion || "-"}</td>
              <td>{install.os || "-"}</td>
              <td>{install.country || "-"}</td>
              <td>{install.lastSeenMs ? moneyDate(install.lastSeenMs) : "-"}</td>
              <td>
                {install.suspended ? (
                  <span className="badge red">suspended</span>
                ) : (
                  <span className="badge green">active</span>
                )}
              </td>
              <td>
                <div className="operator-row-actions">
                  <button
                    className="btn ghost sm"
                    disabled={busy === install.installId}
                    onClick={() =>
                      onAction(install.installId, install.suspended ? "unsuspend" : "suspend")
                    }
                  >
                    {install.suspended ? "Unsuspend" : "Suspend"}
                  </button>
                  <button
                    className="btn danger sm"
                    disabled={busy === install.installId}
                    onClick={() => onAction(install.installId, "delete")}
                  >
                    Delete
                  </button>
                </div>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function AnnouncementsTab({
  broadcasts,
  draft,
  setDraft,
  loading,
  error,
  onPublish,
  onDelete,
}: {
  broadcasts: BroadcastView[];
  draft: { title: string; body: string; priority: string; audience: string; link: string };
  setDraft: (value: {
    title: string;
    body: string;
    priority: string;
    audience: string;
    link: string;
  }) => void;
  loading: boolean;
  error?: string;
  onPublish: () => void;
  onDelete: (id: string) => void;
}) {
  return (
    <div className="operator-grid operator-grid-wide">
      <section className="operator-panel">
        <h2>Announcements</h2>
        {error ? <PanelError message={error} /> : null}
        {loading && broadcasts.length === 0 ? <Skeleton rows={4} /> : null}
        {broadcasts.length === 0 ? <p className="operator-muted">No announcements.</p> : null}
        {broadcasts.map((item) => (
          <div key={item.id} className="operator-provider">
            <div>
              <strong>{item.title}</strong>
              <p>{item.body}</p>
              <p className="operator-muted">
                {item.priority} · {(item.audiences ?? []).join(", ") || "everyone"} ·{" "}
                {moneyDate(item.createdAtMs)}
              </p>
            </div>
            <button className="btn danger sm" onClick={() => onDelete(item.id)}>
              Delete
            </button>
          </div>
        ))}
      </section>
      <aside className="operator-panel">
        <h2>New announcement</h2>
        <div className="operator-stack">
          <input
            placeholder="Title"
            value={draft.title}
            onChange={(event) => setDraft({ ...draft, title: event.target.value })}
          />
          <textarea
            placeholder="Message"
            rows={5}
            value={draft.body}
            onChange={(event) => setDraft({ ...draft, body: event.target.value })}
          />
          <label className="operator-field">
            Priority
            <select
              value={draft.priority}
              onChange={(event) => setDraft({ ...draft, priority: event.target.value })}
            >
              <option value="low">Low</option>
              <option value="normal">Normal</option>
              <option value="high">High</option>
            </select>
          </label>
          <label className="operator-field">
            Audience
            <select
              value={draft.audience}
              onChange={(event) => setDraft({ ...draft, audience: event.target.value })}
            >
              <option value="all">Everyone</option>
              <option value="free">Free</option>
              <option value="pro">Pro</option>
              <option value="agencies">Agencies</option>
              <option value="client_seats">Client seats</option>
            </select>
          </label>
          <input
            placeholder="Follow-up link (optional)"
            value={draft.link}
            onChange={(event) => setDraft({ ...draft, link: event.target.value })}
          />
          <button
            className="btn primary sm"
            onClick={onPublish}
            disabled={!draft.title.trim() || !draft.body.trim()}
          >
            Publish
          </button>
        </div>
      </aside>
    </div>
  );
}

function AiTab({
  providers,
  route,
  draft,
  setDraft,
  busy,
  loading,
  error,
  onSave,
  onTest,
  onDelete,
  onRefreshModels,
  onMove,
  onRoute,
}: {
  providers: ProviderView[];
  route: { mode: string; providerId?: string };
  draft: ProviderDraft;
  setDraft: (value: ProviderDraft) => void;
  busy: boolean;
  loading: boolean;
  error?: string;
  onSave: () => void;
  onTest: (id: string) => void;
  onDelete: (id: string) => void;
  onRefreshModels: (provider: ProviderView) => void;
  onMove: (from: number, to: number) => void;
  onRoute: (mode: string, providerId?: string) => void;
}) {
  if (loading && providers.length === 0) return <Skeleton rows={5} />;
  return (
    <div className="operator-grid operator-grid-wide">
      <section className="operator-panel">
        <h2>Managed AI providers</h2>
        {error ? <PanelError message={error} /> : null}
        <div className="operator-routing">
          <label className="operator-field">
            Routing mode
            <select
              value={route.mode}
              onChange={(event) => onRoute(event.target.value, route.providerId)}
            >
              <option value="auto">Automatic fallback by order</option>
              <option value="pinned">Pin one provider</option>
            </select>
          </label>
          {route.mode === "pinned" ? (
            <label className="operator-field">
              Pinned provider
              <select
                value={route.providerId ?? ""}
                onChange={(event) => onRoute("pinned", event.target.value)}
              >
                <option value="">Choose provider</option>
                {providers.map((provider) => (
                  <option key={provider.providerId} value={provider.providerId}>
                    {provider.label}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
        </div>
        {providers.map((provider, index) => (
          <div key={provider.providerId} className="operator-provider">
            <div>
              <strong>
                {index + 1}. {provider.label}
              </strong>
              <p className="operator-muted">
                {provider.baseUrl} · {provider.model || "no model selected"} ·{" "}
                {provider.enabled ? "enabled" : "disabled"} ·{" "}
                {provider.supportsZdr ? "ZDR" : "standard"}
              </p>
              <p className="operator-muted">
                {provider.apiKeyRef || "no key"} · {provider.lastTestStatus || "not tested"} ·{" "}
                {provider.availableModels.length} models
              </p>
            </div>
            <div className="operator-row-actions">
              <button
                className="btn ghost sm"
                onClick={() => onMove(index, index - 1)}
                disabled={index === 0}
                aria-label="Move up"
              >
                <ArrowUp size={13} />
              </button>
              <button
                className="btn ghost sm"
                onClick={() => onMove(index, index + 1)}
                disabled={index === providers.length - 1}
                aria-label="Move down"
              >
                <ArrowDown size={13} />
              </button>
              <button
                className="btn sm"
                onClick={() =>
                  setDraft({
                    id: provider.providerId,
                    label: provider.label,
                    baseUrl: provider.baseUrl,
                    apiKey: "",
                    model: provider.model,
                    enabled: provider.enabled,
                    supportsZdr: provider.supportsZdr,
                    models: provider.availableModels,
                  })
                }
              >
                Edit
              </button>
              <button className="btn ghost sm" onClick={() => onTest(provider.providerId)}>
                Test
              </button>
              <button className="btn ghost sm" onClick={() => onRefreshModels(provider)}>
                Models
              </button>
              <button className="btn danger sm" onClick={() => onDelete(provider.providerId)}>
                Delete
              </button>
            </div>
          </div>
        ))}
      </section>
      <aside className="operator-panel">
        <h2>{draft.id ? "Edit provider" : "Add provider"}</h2>
        <div className="operator-stack">
          <input
            placeholder="Label (e.g. OpenCode Go)"
            value={draft.label}
            onChange={(event) => setDraft({ ...draft, label: event.target.value })}
          />
          <input
            placeholder="Base URL (e.g. https://api.provider.com/v1)"
            value={draft.baseUrl}
            onChange={(event) => setDraft({ ...draft, baseUrl: event.target.value })}
          />
          <input
            type="password"
            placeholder={draft.id ? "New API key (leave blank to keep)" : "API key"}
            value={draft.apiKey}
            onChange={(event) => setDraft({ ...draft, apiKey: event.target.value })}
          />
          {draft.id && draft.models.length > 0 ? (
            <label className="operator-field">
              Model
              <select
                value={draft.model}
                onChange={(event) => setDraft({ ...draft, model: event.target.value })}
              >
                {draft.models.map((model) => (
                  <option key={model.id} value={model.id}>
                    {model.label && model.label !== model.id
                      ? `${model.label} (${model.id})`
                      : model.id}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
          <label className="operator-check">
            <input
              type="checkbox"
              checked={draft.enabled}
              onChange={(event) => setDraft({ ...draft, enabled: event.target.checked })}
            />{" "}
            Enabled
          </label>
          <label className="operator-check">
            <input
              type="checkbox"
              checked={draft.supportsZdr}
              onChange={(event) => setDraft({ ...draft, supportsZdr: event.target.checked })}
            />{" "}
            Supports zero retention
          </label>
          <button
            className="btn primary sm"
            onClick={onSave}
            disabled={busy || !draft.label.trim() || !draft.baseUrl.trim()}
          >
            {busy ? "Saving…" : draft.id ? "Save provider" : "Save & discover models"}
          </button>
          <button className="btn ghost sm" onClick={() => setDraft(EMPTY_PROVIDER)}>
            Clear
          </button>
          <p className="operator-muted">
            Only label, base URL, and API key are required. Models are read from the provider
            automatically.
          </p>
        </div>
      </aside>
    </div>
  );
}

function VaultTab({
  vault,
  catalog,
  draft,
  loading,
  error,
  onChoose,
  setDraft,
  onSave,
  onTest,
  onDelete,
  smtp,
  emailBusy,
  smtpError,
  onApplySmtp,
  onTestEmail,
}: {
  vault: VaultView[];
  catalog: VaultCatalogKey[];
  draft: { keyId: string; label: string; value: string };
  loading: boolean;
  error?: string;
  onChoose: (keyId: string) => void;
  setDraft: (value: { keyId: string; label: string; value: string }) => void;
  onSave: () => void;
  onTest: (id: string) => void;
  onDelete: (id: string) => void;
  smtp: SmtpStatusView | null;
  emailBusy: string;
  smtpError?: string;
  onApplySmtp: () => void;
  onTestEmail: () => void;
}) {
  if (loading && catalog.length === 0) return <Skeleton rows={5} />;
  const groups = [...new Set(catalog.map((entry) => entry.group))];
  return (
    <div className="operator-grid operator-grid-wide">
      <section className="operator-panel">
        <h2>Secret vault</h2>
        {error ? <PanelError message={error} /> : null}
        <table className="operator-table">
          <thead>
            <tr>
              <th>Key</th>
              <th>Environment</th>
              <th>Hint</th>
              <th>Status</th>
              <th>Rotated</th>
              <th>Test</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {vault.map((item) => (
              <tr key={item.keyId}>
                <td>
                  <strong>{item.keyId}</strong>
                  <br />
                  <span className="operator-muted">{item.label}</span>
                </td>
                <td>{item.environment}</td>
                <td>{item.hint}</td>
                <td>{item.status}</td>
                <td>{moneyDate(item.lastRotatedMs)}</td>
                <td>{item.lastTestStatus || "—"}</td>
                <td>
                  <div className="operator-row-actions">
                    <button className="btn ghost sm" onClick={() => onTest(item.keyId)}>
                      Test
                    </button>
                    <button className="btn danger sm" onClick={() => onDelete(item.keyId)}>
                      Delete
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {vault.length === 0 ? <p className="operator-muted">No secrets stored yet.</p> : null}
      </section>
      <aside className="operator-panel">
        <h2>Add or rotate secret</h2>
        <div className="operator-stack">
          <label className="operator-field">
            Key
            <select value={draft.keyId} onChange={(event) => onChoose(event.target.value)}>
              <option value="">Choose a key…</option>
              {groups.map((group) => (
                <optgroup key={group} label={group}>
                  {catalog
                    .filter((entry) => entry.group === group)
                    .map((entry) => (
                      <option key={entry.keyId} value={entry.keyId}>
                        {entry.label} {entry.configured ? "(configured)" : "(missing)"}
                      </option>
                    ))}
                </optgroup>
              ))}
            </select>
          </label>
          <input
            placeholder="Label"
            value={draft.label}
            onChange={(event) => setDraft({ ...draft, label: event.target.value })}
          />
          <input
            type="password"
            placeholder="Secret value"
            value={draft.value}
            onChange={(event) => setDraft({ ...draft, value: event.target.value })}
          />
          <button
            className="btn primary sm"
            onClick={onSave}
            disabled={!draft.keyId || !draft.value}
          >
            Save secret
          </button>
          <p className="operator-muted">
            Only choose a key, then enter its label and secret. Environment and provider come from
            the catalog. AI provider keys are created automatically.
          </p>
        </div>
        <div className="operator-stack" style={{ marginTop: "1.5rem" }}>
          <h2>Email delivery</h2>
          {smtpError ? <PanelError message={smtpError} /> : null}
          <p className="operator-muted">
            SMTP sends Supabase sign-in email. Lead alerts use the Cloudflare binding to
            hello@keresruntime.com. Outbound sender is <strong>verify@mail.keresruntime.com</strong>
            .
          </p>
          {smtp ? (
            <p className="operator-muted">
              SMTP {smtp.configured ? "configured" : "not configured"} · {smtp.host || "-"}:
              {smtp.port || "-"} · sender {smtp.from} · management token{" "}
              {smtp.managementTokenConfigured ? "present" : "missing"} · lead transport{" "}
              {smtp.leadTransportConfigured ? "present" : "missing"} · alert to {smtp.leadRecipient}
            </p>
          ) : null}
          <div className="operator-row-actions">
            <button className="btn primary sm" disabled={emailBusy !== ""} onClick={onApplySmtp}>
              {emailBusy === "apply" ? "Applying..." : "Save & apply to sign-in"}
            </button>
            <button className="btn sm" disabled={emailBusy !== ""} onClick={onTestEmail}>
              {emailBusy === "test" ? "Sending..." : "Send test alert"}
            </button>
          </div>
          <p className="operator-muted">
            Save the SMTP_* keys above first, then apply. Test alert goes to hello@keresruntime.com.
          </p>
        </div>
      </aside>
    </div>
  );
}

function LeadsTab({
  leads,
  loading,
  error,
  onStatus,
}: {
  leads: LeadView[];
  loading: boolean;
  error?: string;
  onStatus: (id: string, status: LeadView["status"]) => void;
}) {
  if (loading && leads.length === 0) return <Skeleton rows={5} />;
  return (
    <section className="operator-panel">
      <h2>Website build requests</h2>
      {error ? <PanelError message={error} /> : null}
      <p className="operator-muted">
        Submitted from keresruntime.com. Alerts go to hello@keresruntime.com.
      </p>
      <table className="operator-table">
        <thead>
          <tr>
            <th>Received</th>
            <th>Contact</th>
            <th>Task</th>
            <th>Frequency</th>
            <th>Email alert</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {leads.map((lead) => (
            <tr key={lead.requestId}>
              <td>{moneyDate(lead.createdAtMs)}</td>
              <td>
                <strong>{lead.email}</strong>
                <br />
                <span className="operator-muted">{lead.site || "-"}</span>
              </td>
              <td>{lead.task}</td>
              <td>{lead.frequency}</td>
              <td>
                {lead.emailAlertStatus}
                {lead.emailAlertError ? (
                  <>
                    <br />
                    <span className="operator-error">{lead.emailAlertError}</span>
                  </>
                ) : null}
              </td>
              <td>
                <select
                  value={lead.status}
                  onChange={(event) =>
                    onStatus(lead.requestId, event.target.value as LeadView["status"])
                  }
                >
                  <option value="new">New</option>
                  <option value="contacted">Contacted</option>
                  <option value="closed">Closed</option>
                </select>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {leads.length === 0 ? <p className="operator-muted">No build requests yet.</p> : null}
    </section>
  );
}

function AuditTab({
  audit,
  kpis,
  loading,
  error,
}: {
  audit: AuditView[];
  kpis: { adminActions: number };
  loading: boolean;
  error?: string;
}) {
  if (loading && audit.length === 0) return <Skeleton rows={6} />;
  return (
    <section className="operator-panel">
      <h2>Audit</h2>
      {error ? <PanelError message={error} /> : null}
      <div className="operator-kpis operator-kpis-small">
        <Kpi icon={Activity} label="Events" value={audit.length} detail="latest window" />
        <Kpi
          icon={ShieldCheck}
          label="Admin changes"
          value={kpis.adminActions}
          detail="plans, vault, AI"
        />
        <Kpi
          icon={Users}
          label="Actors"
          value={new Set(audit.map((event) => event.actor)).size}
          detail="operators/systems"
        />
      </div>
      <table className="operator-table">
        <thead>
          <tr>
            <th>When</th>
            <th>Action</th>
            <th>Actor</th>
            <th>Target</th>
            <th>Org</th>
          </tr>
        </thead>
        <tbody>
          {audit.map((event) => (
            <tr key={event.eventId}>
              <td>{moneyDate(event.atMs)}</td>
              <td>
                <strong>{event.action}</strong>
              </td>
              <td>{event.actor}</td>
              <td>{event.target || "—"}</td>
              <td>{event.orgId || "—"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function BillingTab({
  billing,
  loading,
  error,
  onTest,
  onMode,
}: {
  billing: BillingStatus | null;
  loading: boolean;
  error?: string;
  onTest: () => void;
  onMode: (mode: "sandbox" | "live") => void;
}) {
  if (!billing) return <Skeleton rows={3} />;
  return (
    <section className="operator-panel">
      <h2>Billing</h2>
      {error ? <PanelError message={error} /> : null}
      <div className="operator-stack">
        <p className={`badge ${billing.mode === "sandbox" ? "amber" : "green"}`}>
          {billing.mode} mode
        </p>
        <p className="operator-muted">
          Product {billing.productConfigured ? "configured" : "missing"} · Plans{" "}
          {billing.plansConfigured ? "configured" : "missing"} · Secret{" "}
          {billing.secretConfigured ? "present" : "missing"} · Public key{" "}
          {billing.publicKeyConfigured ? "present" : "missing"}
        </p>
        {billing.missing.length ? (
          <p className="operator-error">Missing: {billing.missing.join(", ")}</p>
        ) : null}
        <div className="operator-row-actions">
          <button className="btn primary sm" onClick={onTest}>
            Generate sandbox test checkout
          </button>
          <button className="btn sm" onClick={() => onMode("sandbox")} disabled={loading}>
            Use sandbox
          </button>
          <button className="btn danger sm" onClick={() => onMode("live")} disabled={loading}>
            Use live
          </button>
        </div>
        <p className="operator-muted">
          Use Freemius sandbox card 4242 4242 4242 4242. A sandbox purchase must write a sandbox
          webhook and credit the test organization.
        </p>
        <p className="operator-muted">
          If Freemius says “live mode” after clicking Pay, the sandbox token was rejected. Store the
          PRODUCT secret and public keys (Product Settings → API &amp; Keys) in Vault as
          FREEMIUS_SECRET_KEY and FREEMIUS_PUBLIC_KEY. Developer API keys are not enough.
        </p>
      </div>
    </section>
  );
}

function Kpi({
  icon: Icon,
  label,
  value,
  detail,
}: {
  icon: typeof Activity;
  label: string;
  value: string | number;
  detail: string;
}) {
  return (
    <div className="operator-kpi">
      <Icon size={16} />
      <p className="operator-kpi-label">{label}</p>
      <p className="operator-kpi-value">{value}</p>
      <p className="operator-muted">{detail}</p>
    </div>
  );
}
