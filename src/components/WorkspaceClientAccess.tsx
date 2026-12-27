import { useCallback, useEffect, useState } from "react";
import { Copy, KeyRound, Loader2, Plus, Smartphone, Trash2 } from "lucide-react";

import { toKeresError } from "../lib/errors";
import {
  createClientKey,
  listClientKeys,
  listClientSeats,
  revokeClientKey,
  revokeClientSeat,
  type ClientAccessKey,
  type ClientSeat,
} from "../services/tenancy";
import { Badge, Button, Field, Input, toast } from "./ui";

function when(value: number | null): string {
  return value
    ? new Date(value).toLocaleDateString(undefined, { month: "short", day: "numeric" })
    : "—";
}

export function WorkspaceClientAccess({
  orgId,
  workspaceId,
}: {
  orgId: string;
  workspaceId: string;
}) {
  const [keys, setKeys] = useState<ClientAccessKey[]>([]);
  const [seats, setSeats] = useState<ClientSeat[]>([]);
  const [open, setOpen] = useState(false);
  const [label, setLabel] = useState("");
  const [role, setRole] = useState<"viewer" | "operator">("viewer");
  const [days, setDays] = useState(14);
  const [created, setCreated] = useState<ClientAccessKey | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [nextKeys, nextSeats] = await Promise.all([
        listClientKeys(orgId, workspaceId),
        listClientSeats(orgId, workspaceId),
      ]);
      setKeys(nextKeys);
      setSeats(nextSeats);
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setLoading(false);
    }
  }, [orgId, workspaceId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function create() {
    setBusy("create");
    try {
      const key = await createClientKey(orgId, workspaceId, {
        label: label.trim() || "Client access",
        role,
        expiresInDays: Math.max(1, Math.min(30, days)),
      });
      setCreated(key);
      setLabel("");
      setOpen(false);
      await load();
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  }

  async function copyCode() {
    if (!created?.code) return;
    try {
      await navigator.clipboard.writeText(created.code);
      toast("success", "Access key copied.");
    } catch {
      toast("error", "Could not copy the access key.");
    }
  }

  async function revokeKey(key: ClientAccessKey) {
    if (!window.confirm(`Revoke "${key.label}"? Connected clients will be signed out.`)) return;
    setBusy(key.keyId);
    try {
      await revokeClientKey(orgId, workspaceId, key.keyId);
      await load();
      toast("success", "Access key revoked.");
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  }

  async function revokeSeat(seat: ClientSeat) {
    if (!window.confirm(`Revoke ${seat.label || "this client seat"}?`)) return;
    setBusy(seat.seatId);
    try {
      await revokeClientSeat(orgId, workspaceId, seat.seatId);
      await load();
      toast("success", "Client seat revoked.");
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  }

  return (
    <div className="mt-3 rounded-xl border border-line bg-surface p-3" data-testid="client-access">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <p className="flex items-center gap-1.5 text-xs font-semibold text-text">
            <KeyRound size={13} className="text-brand-500" />
            Client access
          </p>
          <p className="mt-0.5 text-[11px] text-muted">
            One-time keys for the client PWA. Shown once; clients create their own passkey.
          </p>
        </div>
        <Button size="sm" variant="secondary" onClick={() => setOpen((value) => !value)}>
          <Plus size={13} /> New key
        </Button>
      </div>

      {created?.code ? (
        <div className="mt-3 rounded-lg border border-brand-500/40 bg-brand-500/5 p-2.5">
          <p className="text-[11px] font-medium text-text">
            Copy this key now. It will not be shown again.
          </p>
          <div className="mt-1.5 flex items-center gap-2">
            <code className="min-w-0 flex-1 break-all rounded bg-surface2 px-2 py-1.5 text-[11px] text-text">
              {created.code}
            </code>
            <Button size="sm" variant="secondary" onClick={() => void copyCode()}>
              <Copy size={12} /> Copy
            </Button>
          </div>
        </div>
      ) : null}

      {open ? (
        <div className="mt-3 grid gap-2 sm:grid-cols-[1fr_auto_auto_auto]">
          <Field label="Label">
            <Input
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              placeholder="Acme — Sarah"
              maxLength={80}
            />
          </Field>
          <Field label="Role">
            <select
              className="w-full rounded-lg border border-line bg-surface px-2 py-1.5 text-xs text-text"
              value={role}
              onChange={(event) =>
                setRole(event.target.value === "operator" ? "operator" : "viewer")
              }
            >
              <option value="viewer">Viewer</option>
              <option value="operator">Operator</option>
            </select>
          </Field>
          <Field label="Expires">
            <select
              className="w-full rounded-lg border border-line bg-surface px-2 py-1.5 text-xs text-text"
              value={days}
              onChange={(event) => setDays(Number(event.target.value) || 14)}
            >
              {[1, 3, 7, 14, 30].map((value) => (
                <option key={value} value={value}>
                  {value} day{value === 1 ? "" : "s"}
                </option>
              ))}
            </select>
          </Field>
          <div className="flex items-end">
            <Button
              size="sm"
              onClick={() => void create()}
              disabled={busy === "create"}
              className="w-full"
            >
              {busy === "create" ? <Loader2 size={13} className="animate-spin" /> : null}
              Create
            </Button>
          </div>
        </div>
      ) : null}

      {loading ? (
        <p className="mt-3 text-[11px] text-muted">Loading client access…</p>
      ) : (
        <div className="mt-3 space-y-3">
          <div>
            <p className="mb-1 text-[11px] font-medium text-faint">Keys</p>
            {keys.length === 0 ? (
              <p className="text-[11px] text-muted">No client keys yet.</p>
            ) : (
              <ul className="space-y-1.5">
                {keys.map((key) => (
                  <li
                    key={key.keyId}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-surface2/60 px-2 py-1.5"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-[11px] font-medium text-text">
                        {key.label}{" "}
                        <Badge tone={key.status === "active" ? "success" : "neutral"}>
                          {key.status}
                        </Badge>
                      </p>
                      <p className="text-[10.5px] text-muted">
                        {key.role} · expires {when(key.expiresAtMs)}
                        {key.lastUsedAtMs ? ` · used ${when(key.lastUsedAtMs)}` : ""}
                      </p>
                    </div>
                    {key.status === "active" ? (
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => void revokeKey(key)}
                        disabled={busy === key.keyId}
                      >
                        <Trash2 size={12} /> Revoke
                      </Button>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div>
            <p className="mb-1 text-[11px] font-medium text-faint">Seats</p>
            {seats.length === 0 ? (
              <p className="text-[11px] text-muted">No clients connected yet.</p>
            ) : (
              <ul className="space-y-1.5">
                {seats.map((seat) => (
                  <li
                    key={seat.seatId}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-surface2/60 px-2 py-1.5"
                  >
                    <div className="min-w-0">
                      <p className="flex items-center gap-1.5 truncate text-[11px] font-medium text-text">
                        <Smartphone size={11} />
                        {seat.label || "Client seat"}{" "}
                        <Badge tone={seat.status === "active" ? "success" : "neutral"}>
                          {seat.status}
                        </Badge>
                      </p>
                      <p className="text-[10.5px] text-muted">
                        {seat.deviceName || "Waiting for device"} · {seat.role}
                        {seat.lastSeenAtMs ? ` · seen ${when(seat.lastSeenAtMs)}` : ""}
                      </p>
                    </div>
                    {seat.status !== "revoked" ? (
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => void revokeSeat(seat)}
                        disabled={busy === seat.seatId}
                      >
                        <Trash2 size={12} /> Revoke
                      </Button>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
