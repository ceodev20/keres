import { useEffect, useState } from "react";
import { Check, Crown, Loader2, Sparkles } from "lucide-react";

import { Badge, Button, toast } from "../ui";
import { toKeresError } from "../../lib/errors";
import { useSettingsRefresh } from "../../lib/settingsRefresh";
import { tryOpenExternalUrl } from "../../services/opener";
import {
  getBillingCatalog,
  startBillingCheckout,
  type BillingCatalog,
  type BillingProduct,
} from "../../services/billing";

function price(product: BillingProduct): string {
  if (product.priceCents === 0) return "Free";
  return `$${(product.priceCents / 100).toFixed(0)}`;
}

function PlanCard({
  product,
  highlighted,
  busy,
  onChoose,
  actionLabel,
}: {
  product: BillingProduct;
  highlighted: boolean;
  busy: string;
  onChoose: (sku: string) => void;
  actionLabel?: string;
}) {
  const isAgency = product.sku === "plan_agency";
  return (
    <div
      className={`relative flex h-full flex-col rounded-2xl border p-4 transition-colors ${
        highlighted
          ? "border-brand-500/60 bg-gradient-to-b from-brand-500/10 to-surface shadow-glow-sm"
          : "border-line bg-surface"
      }`}
    >
      {isAgency ? (
        <span className="absolute -top-2.5 left-4 rounded-full bg-brand-gradient px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-white">
          Best for agencies
        </span>
      ) : null}
      <div className="flex items-center justify-between">
        <h3 className="text-sm font-semibold text-text">{product.name}</h3>
        {product.sku === "plan_pro" ? <Crown size={14} className="text-brand-500" /> : null}
      </div>
      <p className="mt-2 text-2xl font-semibold tracking-tight text-text">
        {price(product)}
        {product.priceCents > 0 ? <span className="text-xs font-normal text-muted">/mo</span> : null}
      </p>
      <ul className="mt-3 flex-1 space-y-1.5 text-xs text-muted">
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> {product.credits.toLocaleString()} credits / month
        </li>
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> {product.workspaceLimit} workspace
          {product.workspaceLimit === 1 ? "" : "s"}
        </li>
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> Remote access from phone, tablet, iPad,
          or any browser
        </li>
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> 24/7 scheduled cloud runs
        </li>
        {isAgency ? (
          <li className="flex items-center gap-1.5">
            <Check size={12} className="text-success" /> Client seats, messages, RBAC
          </li>
        ) : null}
      </ul>
      <Button
        className="mt-4 w-full"
        size="sm"
        variant={highlighted ? "primary" : "secondary"}
        disabled={busy === product.sku || product.priceCents === 0}
        onClick={() => onChoose(product.sku)}
      >
        {busy === product.sku ? <Loader2 size={13} className="animate-spin" /> : null}
        {product.priceCents === 0 ? "Included" : actionLabel ?? `Choose ${product.name}`}
      </Button>
    </div>
  );
}

export function PricingTable({
  orgId,
  compact = false,
  planSku,
}: {
  orgId?: string;
  compact?: boolean;
  planSku?: string;
}) {
  const [catalog, setCatalog] = useState<BillingCatalog | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState("");
  const [quantity, setQuantity] = useState(1);

  const load = () => {
    setError("");
    void getBillingCatalog()
      .then(setCatalog)
      .catch((cause) => setError(toKeresError(cause).message));
  };
  useEffect(load, []);
  useSettingsRefresh(load);

  const buy = async (sku: string) => {
    setBusy(sku);
    try {
      const url = await startBillingCheckout(sku, quantity, orgId);
      const opened = await tryOpenExternalUrl(url);
      if (!opened) {
        await navigator.clipboard?.writeText(url).catch(() => undefined);
        toast("info", "Checkout link copied. Paste it in your browser.");
      }
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  };

  if (error) {
    return (
      <div className="rounded-xl border border-line bg-surface2 p-3 text-xs text-muted">
        Plans could not load.{" "}
        <button className="font-medium text-brand-500" onClick={load} type="button">
          Try again
        </button>
      </div>
    );
  }
  if (!catalog) {
    return (
      <div className="grid gap-3 sm:grid-cols-3">
        {[0, 1, 2].map((index) => (
          <div key={index} className="skeleton h-44 rounded-2xl" />
        ))}
      </div>
    );
  }

  const upgrades = catalog.products.filter((product) => {
    if (product.kind !== "plan" || product.priceCents === 0) return false;
    if (planSku === "plan_agency") return false;
    if (planSku === "plan_pro") return product.sku === "plan_agency";
    return product.sku === "plan_pro" || product.sku === "plan_agency";
  });
  const packs = catalog.products.filter((product) => product.kind === "pack");

  return (
    <div className="space-y-4">
      {planSku === "plan_agency" ? (
        <div className="rounded-xl border border-line bg-surface2/50 p-3 text-xs text-muted">
          Agency is your current plan. There is no higher plan to upgrade to.
        </div>
      ) : (
        <div className={`grid gap-3 ${compact ? "sm:grid-cols-2" : "sm:grid-cols-2"}`}>
          {upgrades.map((product) => (
            <PlanCard
              key={product.sku}
              product={product}
              highlighted={product.sku === "plan_agency"}
              busy={busy}
              actionLabel={
                planSku === "plan_pro" && product.sku === "plan_agency"
                  ? "Upgrade to Agency"
                  : undefined
              }
              onChoose={(sku) => void buy(sku)}
            />
          ))}
        </div>
      )}

      <div className="rounded-2xl border border-line bg-surface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Sparkles size={14} className="text-brand-500" />
            <p className="text-xs font-semibold text-text">Credit packs</p>
            <Badge tone="neutral">Never expire</Badge>
          </div>
          <label className="flex items-center gap-2 text-xs text-muted">
            Quantity
            <select
              value={quantity}
              onChange={(event) => setQuantity(Number(event.target.value))}
              className="rounded-lg border border-line bg-surface px-2 py-1 text-xs text-text"
            >
              {Array.from({ length: 10 }, (_, index) => index + 1).map((value) => (
                <option key={value} value={value}>
                  {value}
                </option>
              ))}
            </select>
          </label>
        </div>
        <div className="mt-3 grid gap-2 sm:grid-cols-3">
          {packs.map((product) => (
            <Button
              key={product.sku}
              size="sm"
              variant="secondary"
              className="justify-between"
              disabled={busy === product.sku}
              onClick={() => void buy(product.sku)}
            >
              <span>
                {product.credits.toLocaleString()} credits
                {product.bonusPercent > 0 ? ` · +${product.bonusPercent}%` : ""}
              </span>
              <span className="font-semibold">
                {busy === product.sku ? <Loader2 size={13} className="animate-spin" /> : `$${(product.priceCents / 100).toFixed(0)}`}
              </span>
            </Button>
          ))}
        </div>
      </div>
      <p className="text-[11px] text-faint">
        Monthly plan credits renew with your plan. Pack credits never expire. Taxes and invoices
        are handled by Freemius.
      </p>
    </div>
  );
}
