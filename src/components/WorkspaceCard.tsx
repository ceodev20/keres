import { useCallback, useEffect, useState } from "react";
import { Archive, Building2, Coins, Loader2, Pencil, Plus, RefreshCw } from "lucide-react";
import { Link } from "react-router-dom";

import { Button, Card, CardBody, CardHeader, Field, Input, Switch, toast } from "./ui";
import { WorkspaceClientAccess } from "./WorkspaceClientAccess";
import { toKeresError } from "../lib/errors";
import { useSettingsRefresh } from "../lib/settingsRefresh";
import { getBillingSummary, type BillingSummary } from "../services/billing";
import {
  createWorkspace,
  getCredits,
  listTenancy,
  setWorkspaceAvailability,
  updateWorkspaceInfo,
  updateWorkspaceSettings,
  type CreditSummary,
  type TenancyOrg,
  type TenancyWorkspace,
} from "../services/tenancy";
import { useWorkspaceStore } from "../stores/workspaceStore";

const PLAN_LABEL: Record<string, string> = {
  plan_free: "Free",
  plan_plus: "Plus",
  plan_pro: "Pro",
  plan_agency: "Agency",
};

function planLabel(sku: string | undefined, fallback: string): string {
  return PLAN_LABEL[sku ?? ""] ?? (fallback === "pro" ? "Pro" : fallback === "plus" ? "Plus" : "Free");
}

function WorkspaceRow({
  org,
  workspace,
  planSku,
  onChanged,
}: {
  org: TenancyOrg;
  workspace: TenancyWorkspace;
  planSku?: string;
  onChanged: () => void;
}) {
  const availability = workspace.availability;
  const [budget, setBudget] = useState(
    workspace.creditBudget && workspace.creditBudget > 0 ? String(workspace.creditBudget) : "",
  );
  const [pauseClient, setPauseClient] = useState(Boolean(availability?.pauseClientAccess));
  const [pauseExecution, setPauseExecution] = useState(Boolean(availability?.pauseExecution));
  const [busy, setBusy] = useState("");

  const paid = (planSku ?? (org.org.plan === "pro" ? "plan_pro" : "plan_free")) !== "plan_free";
  const agency = planSku === "plan_pro" || planSku === "plan_agency";
  const plan = planLabel(planSku, org.org.plan);

  const save = async () => {
    setBusy("save");
    try {
      const settings: Record<string, unknown> = {};
      const parsedBudget = Math.max(0, Math.floor(Number(budget) || 0));
      if (parsedBudget > 0) settings.creditBudget = parsedBudget;
      if (Object.keys(settings).length > 0) {
        await updateWorkspaceSettings(org.org.orgId, workspace.workspaceId, settings);
      }
      const paused = pauseClient || pauseExecution;
      await setWorkspaceAvailability(org.org.orgId, workspace.workspaceId, {
        mode: paused ? "paused" : "always",
        pauseClientAccess: pauseClient,
        pauseExecution,
        pausedUntilMs: 0,
        reason: paused ? "Set from Keres Desktop" : "",
        timezone: availability?.timezone ?? "UTC",
        windows: availability?.windows ?? [],
      });
      toast("success", `${workspace.name} saved`);
      onChanged();
    } catch (error) {
      toast("error", toKeresError(error).message);
    } finally {
      setBusy("");
    }
  };

  async function rename() {
    const name = window.prompt("Workspace name", workspace.name)?.trim();
    if (!name || name === workspace.name) return;
    setBusy("rename");
    try {
      await updateWorkspaceInfo(org.org.orgId, workspace.workspaceId, { name });
      toast("success", "Workspace renamed.");
      onChanged();
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  }

  async function archive() {
    if (
      !window.confirm(
        `Archive ${workspace.name}? It disappears from the workspace list; its data is not deleted.`,
      )
    ) {
      return;
    }
    setBusy("archive");
    try {
      await updateWorkspaceInfo(org.org.orgId, workspace.workspaceId, { status: "archived" });
      toast("success", "Workspace archived.");
      onChanged();
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  }

  if (workspace.personal) {
    return (
      <div className="rounded-xl border border-line bg-surface2/40 p-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <p className="text-sm font-semibold text-text">
              {paid ? "Default workspace" : workspace.name}
            </p>
            <p className="mt-0.5 text-xs text-muted">
              {paid ? "Default workspace" : "Personal workspace"} · {plan} plan · {workspace.role}
            </p>
          </div>
          <Link
            to="/settings#billing"
            className="inline-flex items-center rounded-lg border border-line bg-surface px-2.5 py-1.5 text-xs font-medium text-text transition-colors hover:bg-surface2"
          >
            {paid ? "Manage plan" : "See plans"}
          </Link>
        </div>
        {paid ? (
          <p className="mt-2 text-[11px] text-muted">
            Create another workspace above to keep client work separate.
          </p>
        ) : null}
      </div>
    );
  }

  return (
    <div className="rounded-xl border border-line bg-surface2/40 p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <p className="text-sm font-semibold text-text">{workspace.name}</p>
          <p className="text-xs text-faint">
            Client workspace · {workspace.role}
          </p>
        </div>
        <div className="flex items-center gap-1.5">
          <span
            className={`rounded-full px-2 py-0.5 text-[11px] ${
              pauseClient || pauseExecution
                ? "bg-warning/15 text-warning"
                : "bg-success/15 text-success"
            }`}
          >
            {pauseClient || pauseExecution ? "Paused" : "Active"}
          </span>
          <Button size="sm" variant="ghost" onClick={() => void rename()} disabled={Boolean(busy)}>
            <Pencil size={12} /> Rename
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => void archive()}
            disabled={Boolean(busy)}
          >
            <Archive size={12} /> Archive
          </Button>
        </div>
      </div>

      <div className="mt-3 grid gap-3 sm:grid-cols-2">
        <Field label="Credit budget" hint="0 = use the organization wallet only.">
          <Input
            type="number"
            min={0}
            placeholder="0"
            value={budget}
            onChange={(event) => setBudget(event.target.value)}
          />
        </Field>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-5">
        <label className="flex items-center gap-2 text-xs text-muted">
          <Switch checked={pauseClient} onChange={setPauseClient} label="Pause client access" />
          Pause client access
        </label>
        <label className="flex items-center gap-2 text-xs text-muted">
          <Switch checked={pauseExecution} onChange={setPauseExecution} label="Pause execution" />
          Pause execution
        </label>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void save()}
          disabled={Boolean(busy)}
        >
          {busy === "save" ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : null}
          Save
        </Button>
      </div>

      {agency ? (
        <WorkspaceClientAccess orgId={org.org.orgId} workspaceId={workspace.workspaceId} />
      ) : null}
    </div>
  );
}

export function WorkspaceCard() {
  const [orgs, setOrgs] = useState<TenancyOrg[]>([]);
  const [credits, setCredits] = useState<Record<string, CreditSummary>>({});
  const [billing, setBilling] = useState<Record<string, BillingSummary>>({});
  const [creatingOrg, setCreatingOrg] = useState("");
  const [newName, setNewName] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const list = await listTenancy();
      setOrgs(list);
      const [creditEntries, billingEntries] = await Promise.all([
        Promise.all(
          list.map(async (org) => {
            try {
              return [org.org.orgId, await getCredits(org.org.orgId)] as const;
            } catch {
              return null;
            }
          }),
        ),
        Promise.all(
          list.map(async (org) => {
            try {
              return [org.org.orgId, await getBillingSummary(org.org.orgId)] as const;
            } catch {
              return null;
            }
          }),
        ),
      ]);
      setCredits(Object.fromEntries(creditEntries.filter((entry) => entry !== null)));
      setBilling(Object.fromEntries(billingEntries.filter((entry) => entry !== null)));
    } catch (err) {
      setError(toKeresError(err).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);
  useSettingsRefresh(() => void load());

  async function create(orgId: string) {
    const name = newName.trim() || "Client workspace";
    setCreatingOrg(orgId);
    try {
      await createWorkspace(orgId, name);
      setNewName("");
      setCreatingOrg("");
      await load();
      await useWorkspaceStore.getState().load();
      toast("success", `${name} created.`);
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    }
  }

  return (
    <Card>
      <CardHeader
        title="Workspaces"
        description="Default and client workspaces, plan limits, budgets, availability, and client access."
        actions={
          <Button size="sm" variant="ghost" onClick={() => void load()} disabled={loading}>
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            Refresh
          </Button>
        }
      />
      <CardBody className="space-y-4">
        {error ? (
          <p className="text-xs text-danger">{error}</p>
        ) : loading && orgs.length === 0 ? (
          <p className="text-xs text-muted">Loading workspaces…</p>
        ) : orgs.length === 0 ? (
          <p className="text-xs text-muted">
            Sign in to a Keres account to manage workspaces.
          </p>
        ) : (
          orgs.map((org) => {
            const wallet = credits[org.org.orgId]?.wallet;
            const summary = billing[org.org.orgId];
            const planSku = summary?.plan.sku ?? (org.org.plan === "pro" ? "plan_pro" : org.org.plan === "plus" ? "plan_plus" : "plan_free");
            const limit =
              summary?.plan.workspaceLimit ??
              (planSku === "plan_pro" ? -1 : planSku === "plan_plus" ? 5 : 1);
            const active = org.workspaces.length;
            const canCreate = planSku !== "plan_free" && (limit < 0 || active < limit);
            return (
              <div key={org.org.orgId} className="space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2 text-sm font-semibold text-text">
                    <Building2 className="h-4 w-4 text-brand-500" />
                    {org.org.name}
                    <span className="rounded-full bg-surface2 px-2 py-0.5 text-[11px] text-muted">
                      {org.role}
                    </span>
                    <span className="rounded-full bg-surface2 px-2 py-0.5 text-[11px] text-muted">
                      {PLAN_LABEL[planSku] ?? "Free"} · {active}/{limit} workspaces
                    </span>
                  </div>
                  <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
                    <span className="inline-flex items-center gap-1.5">
                      <Coins className="h-3.5 w-3.5" />
                      {wallet
                        ? `${wallet.balanceCredits.toLocaleString()} credits`
                        : "Credits unavailable"}
                    </span>
                    {canCreate ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => {
                          setCreatingOrg(creatingOrg === org.org.orgId ? "" : org.org.orgId);
                          setNewName("");
                        }}
                      >
                        <Plus size={13} /> New workspace
                      </Button>
                    ) : null}
                  </div>
                </div>

                {creatingOrg === org.org.orgId ? (
                  <div className="flex flex-wrap items-end gap-2 rounded-xl border border-line bg-surface p-3">
                    <Field label="Workspace name">
                      <Input
                        autoFocus
                        value={newName}
                        onChange={(event) => setNewName(event.target.value)}
                        placeholder="Acme — Client A"
                        maxLength={80}
                        onKeyDown={(event) => {
                          if (event.key === "Enter") void create(org.org.orgId);
                          if (event.key === "Escape") setCreatingOrg("");
                        }}
                      />
                    </Field>
                    <Button
                      size="sm"
                      onClick={() => void create(org.org.orgId)}
                      disabled={loading}
                    >
                      Create
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setCreatingOrg("")}>
                      Cancel
                    </Button>
                  </div>
                ) : null}

                {!canCreate && planSku === "plan_free" ? (
                  <p className="text-[11px] text-muted">
                    Free includes one workspace. Upgrade to add client workspaces.
                  </p>
                ) : null}

                <div className="space-y-2">
                  {org.workspaces.map((workspace) => (
                    <WorkspaceRow
                      key={workspace.workspaceId}
                      org={org}
                      workspace={workspace}
                      planSku={planSku}
                      onChanged={() => void load()}
                    />
                  ))}
                </div>
              </div>
            );
          })
        )}
      </CardBody>
    </Card>
  );
}
