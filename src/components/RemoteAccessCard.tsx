import { useEffect, useState } from "react";
import { Copy, Eye, EyeOff, KeyRound, Plus, Trash2 } from "lucide-react";

import {
  createRemotePasskey,
  listRemotePasskeys,
  revealRemotePasskey,
  revokeRemotePasskey,
} from "../services/cloud";
import { toKeresError } from "../lib/errors";
import type { CloudRemotePasskey } from "../types";
import { Button } from "./ui";

export function RemoteAccessCard() {
  const [passkeys, setPasskeys] = useState<CloudRemotePasskey[]>([]);
  const [revealed, setRevealed] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [copied, setCopied] = useState("");

  const load = async () => {
    try {
      setPasskeys(await listRemotePasskeys());
    } catch (cause) {
      setError(toKeresError(cause).message);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const create = async () => {
    setBusy("create");
    setError("");
    try {
      const created = await createRemotePasskey();
      if (created.passkey) {
        setRevealed((current) => ({ ...current, [created.id]: created.passkey as string }));
      }
      await load();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  };

  const toggle = async (passkey: CloudRemotePasskey) => {
    if (revealed[passkey.id]) {
      setRevealed((current) => {
        const next = { ...current };
        delete next[passkey.id];
        return next;
      });
      return;
    }
    setBusy(passkey.id);
    setError("");
    try {
      const value = await revealRemotePasskey(passkey.id);
      if (value.passkey) {
        setRevealed((current) => ({ ...current, [passkey.id]: value.passkey as string }));
      }
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  };

  const copy = async (id: string) => {
    const value = revealed[id];
    if (!value) return;
    try {
      await navigator.clipboard.writeText(value);
      setCopied(id);
      window.setTimeout(() => setCopied(""), 1600);
    } catch {
      setError("Could not copy the passkey.");
    }
  };

  const revoke = async (id: string) => {
    if (!window.confirm("Revoke this passkey? The connected phone will be signed out.")) return;
    setBusy(id);
    setError("");
    try {
      await revokeRemotePasskey(id);
      setRevealed((current) => {
        const next = { ...current };
        delete next[id];
        return next;
      });
      await load();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  };

  return (
    <div className="mt-3 space-y-3 border-t border-line pt-3" data-testid="remote-access-card">
      <div className="flex items-start justify-between gap-3">
        <div>
          <p className="flex items-center gap-2 text-sm font-medium text-text">
            <KeyRound size={14} className="text-brand-500" aria-hidden="true" />
            Remote access
          </p>
          <p className="mt-1 text-xs text-muted">
            Generate one passkey per phone. Enter it once in Keres Remote; no email sign-in.
          </p>
        </div>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void create()}
          disabled={busy === "create"}
        >
          <Plus size={13} /> Generate
        </Button>
      </div>

      {passkeys.length === 0 ? (
        <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
          No device passkeys yet. Generate one, then enter it in the mobile app.
        </p>
      ) : (
        <ul className="space-y-2">
          {passkeys.map((passkey) => (
            <li key={passkey.id} className="rounded-lg border border-line bg-surface2 px-3 py-2">
              <div className="flex flex-wrap items-center gap-2">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-xs font-medium text-text">{passkey.label}</p>
                  <p className="mt-0.5 text-[11px] text-muted">
                    {passkey.deviceName
                      ? `Connected to ${passkey.deviceName}`
                      : "Waiting for a phone"}
                    {passkey.lastUsedAt ? " · used" : ""}
                  </p>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => void toggle(passkey)}
                  disabled={busy === passkey.id}
                >
                  {revealed[passkey.id] ? <EyeOff size={13} /> : <Eye size={13} />}
                  {revealed[passkey.id] ? "Hide" : "Show"}
                </Button>
                {revealed[passkey.id] ? (
                  <Button size="sm" variant="ghost" onClick={() => void copy(passkey.id)}>
                    <Copy size={13} /> {copied === passkey.id ? "Copied" : "Copy"}
                  </Button>
                ) : null}
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => void revoke(passkey.id)}
                  disabled={busy === passkey.id}
                >
                  <Trash2 size={13} />
                </Button>
              </div>
              {revealed[passkey.id] ? (
                <code className="mt-2 block break-all rounded bg-surface px-2 py-1.5 text-[11px] text-muted">
                  {revealed[passkey.id]}
                </code>
              ) : null}
            </li>
          ))}
        </ul>
      )}
      {error ? <p className="text-xs text-danger">{error}</p> : null}
    </div>
  );
}
