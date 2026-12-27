import { useEffect, useState } from "react";
import { Check, Crown, Loader2, Sparkles } from "lucide-react";

import { Badge, Button, toast } from "../ui";
import { toKeresError } from "../../lib/errors";
import { FALLBACK_BILLING_CATALOG } from "../../lib/billingFallback";
import { useSettingsRefresh } from "../../lib/settingsRefresh";
import { tryOpenExternalUrl } from "../../services/opener";
import { useAuthStore } from "../../stores/authStore";
import {
  getBillingCatalog,
  startBillingCheckout,
  type BillingCatalog,
  type BillingProduct,
} from "../../services/billing";

function dollars(cents: number): string {
  return `$${(cents / 100).toFixed(0)}`;
}

function price(product: BillingProduct): string {
  if (product.priceCents === 0) return "Free";
  return dollars(product.priceCents);
}

function focusSignIn() {
  const section = document.getElementById("account-section");
  section?.scrollIntoView({ behavior: "smooth", block: "center" });
  window.setTimeout(() => {
    const input = document.getElementById("account-email") as HTMLInputElement | null;
    input?.focus();
  }, 250);
  toast("info", "Sign in to buy — we'll email you a one-time link.");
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
  const isPro = product.sku === "plan_pro";
  const isPlus = product.sku === "plan_plus";
  const alwaysOnIncluded = product.alwaysOnIncluded ?? (isPro ? 1 : 0);
  return (
    <div
      className={`relative flex h-full flex-col rounded-2xl border p-4 transition-colors ${
        highlighted
          ? "border-brand-500/60 bg-gradient-to-b from-brand-500/10 to-surface shadow-glow-sm"
          : "border-line bg-surface"
      }`}
    >
      {isPlus || isPro ? (
        <span className="absolute -top-2.5 left-4 rounded-full bg-brand-gradient px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-white">
          {isPlus ? "Most popular" : "Best for teams"}
        </span>
      ) : null}
      <div className="flex items-center justify-between">
        <h3 className="text-sm font-semibold text-text">{product.name}</h3>
        {isPro ? (
          <Crown size={14} className="text-brand-500" />
        ) : isPlus ? (
          <Sparkles size={14} className="text-brand-500" />
        ) : null}
      </div>
      <p className="mt-2 text-2xl font-semibold tracking-tight text-text">
        {price(product)}
        {product.priceCents > 0 ? (
          <span className="text-xs font-normal text-muted">/mo</span>
        ) : null}
      </p>
      {alwaysOnIncluded > 0 ? (
        <p className="mt-1 text-xs font-medium text-brand-500">
          Includes {alwaysOnIncluded} Always-On workspace{alwaysOnIncluded === 1 ? "" : "s"}
        </p>
      ) : null}
      <ul className="mt-3 flex-1 space-y-1.5 text-xs text-muted">
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> {product.credits.toLocaleString()} credits /
          month
        </li>
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" />
          {product.workspaceLimit < 0 ? "Unlimited" : product.workspaceLimit} workspace
          {product.workspaceLimit === 1 ? "" : "s"}
        </li>
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> Remote access from phone, tablet, iPad, or
          any browser
        </li>
        <li className="flex items-center gap-1.5">
          <Check size={12} className="text-success" /> 24/7 scheduled cloud runs
        </li>
        {alwaysOnIncluded > 0 ? (
          <li className="flex items-center gap-1.5">
            <Check size={12} className="text-success" /> Includes {alwaysOnIncluded} Always-On
            workspace{alwaysOnIncluded === 1 ? "" : "s"}
          </li>
        ) : null}
        {isPro ? (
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
        data-testid={`buy-${product.sku}`}
      >
        {busy === product.sku ? <Loader2 size={13} className="animate-spin" /> : null}
        {product.priceCents === 0
          ? "Included"
          : (actionLabel ?? `Buy ${product.name} — ${price(product)}/mo`)}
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
  const signedIn = useAuthStore((state) => state.status?.signedIn ?? false);
  const [catalog, setCatalog] = useState<BillingCatalog | null>(null);
  const [fallback, setFallback] = useState(false);
  const [busy, setBusy] = useState("");
  const [creditQuantity, setCreditQuantity] = useState(1);

  const load = () => {
    void getBillingCatalog()
      .then((next) => {
        if (next.products.length === 0) {
          setCatalog(FALLBACK_BILLING_CATALOG);
          setFallback(true);
        } else {
          setCatalog(next);
          setFallback(false);
        }
      })
      .catch(() => {
        setCatalog(FALLBACK_BILLING_CATALOG);
        setFallback(true);
      });
  };
  useEffect(load, []);
  useSettingsRefresh(load);

  const buy = async (sku: string, quantity = 1) => {
    if (!signedIn) {
      focusSignIn();
      return;
    }
    setBusy(sku);
    try {
      const url = await startBillingCheckout(sku, quantity, orgId);
      const opened = await tryOpenExternalUrl(url);
      if (!opened.ok) {
        await navigator.clipboard?.writeText(url).catch(() => undefined);
        toast("info", "Checkout link copied. Paste it in your browser.");
      }
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setBusy("");
    }
  };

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
    if (planSku === "plan_pro") return false;
    if (planSku === "plan_plus") return product.sku === "plan_pro";
    return product.sku === "plan_plus" || product.sku === "plan_pro";
  });
  const paidPlan = planSku === "plan_plus" || planSku === "plan_pro";
  const packs = paidPlan ? catalog.products.filter((product) => product.kind === "pack") : [];
  const addons = paidPlan ? catalog.products.filter((product) => product.kind === "addon") : [];

  return (
    <div className="space-y-4">
      {!signedIn ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-line bg-surface2/60 px-3 py-2 text-xs text-muted">
          <span>You can browse plans now. Sign in under Account &amp; devices to buy.</span>
          <button
            type="button"
            className="font-medium text-brand-500"
            onClick={focusSignIn}
            data-testid="pricing-signin"
          >
            Sign in to buy
          </button>
        </div>
      ) : null}
      {fallback ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-line bg-surface2/60 px-3 py-2 text-xs text-muted">
          <span>Live prices couldn&apos;t load — showing saved prices.</span>
          <button type="button" className="font-medium text-brand-500" onClick={load}>
            Retry
          </button>
        </div>
      ) : null}

      {planSku === "plan_pro" ? (
        <div className="rounded-xl border border-line bg-surface2/50 p-3 text-xs text-muted">
          Pro is your current plan. It includes 1 Always-On workspace. You can add extra Always-On
          workspaces or credits below.
        </div>
      ) : (
        <div className={`grid gap-3 ${compact ? "sm:grid-cols-2" : "sm:grid-cols-2"}`}>
          {upgrades.map((product) => (
            <PlanCard
              key={product.sku}
              product={product}
              highlighted={product.sku === "plan_plus"}
              busy={busy}
              actionLabel={
                product.sku === "plan_pro"
                  ? `Upgrade to Pro — ${price(product)}/mo`
                  : product.sku === "plan_plus"
                    ? `Start with Plus — ${price(product)}/mo`
                    : undefined
              }
              onChoose={(sku) => void buy(sku, 1)}
            />
          ))}
        </div>
      )}

      {addons.length > 0 ? (
        <div className="rounded-2xl border border-line bg-surface p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Sparkles size={14} className="text-brand-500" />
              <p className="text-xs font-semibold text-text">Always-On workspace</p>
              <Badge tone="neutral">Runs 24/7</Badge>
            </div>
          </div>
          <p className="mt-1.5 text-xs text-muted">
            Keep live watches running while this computer sleeps. One workspace per add-on.
          </p>
          <div className="mt-3 grid gap-2 sm:grid-cols-2">
            {addons.map((product) => (
              <Button
                key={product.sku}
                size="sm"
                variant="secondary"
                className="justify-between"
                disabled={busy === product.sku}
                onClick={() => void buy(product.sku, 1)}
                data-testid={`buy-${product.sku}`}
              >
                <span>{planSku === "plan_pro" ? "Add another Always-On" : "Buy Always-On"}</span>
                <span className="font-semibold">
                  {busy === product.sku ? (
                    <Loader2 size={13} className="animate-spin" />
                  ) : (
                    `${price(product)}/mo`
                  )}
                </span>
              </Button>
            ))}
          </div>
          <p className="mt-2 text-[11px] text-faint">
            Or bring your own server — free on Plus and Pro. You only pay your VPS provider.
          </p>
        </div>
      ) : null}

      {packs.length > 0 ? (
        <div className="rounded-2xl border border-line bg-surface p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Sparkles size={14} className="text-brand-500" />
              <p className="text-xs font-semibold text-text">Cloud credits</p>
              <Badge tone="neutral">Never expire</Badge>
            </div>
            <label className="flex items-center gap-2 text-xs text-muted">
              Quantity
              <select
                value={creditQuantity}
                onChange={(event) => setCreditQuantity(Number(event.target.value))}
                className="rounded-lg border border-line bg-surface px-2 py-1 text-xs text-text"
                data-testid="credit-quantity"
              >
                {Array.from({ length: 10 }, (_, index) => index + 1).map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <p className="mt-1.5 text-xs text-muted">
            Top up for cloud runs, managed AI and app actions.
          </p>
          <div className="mt-3 grid gap-2 sm:grid-cols-2">
            {packs.map((product) => {
              const totalCredits = product.credits * creditQuantity;
              const totalCents = product.priceCents * creditQuantity;
              return (
                <Button
                  key={product.sku}
                  size="sm"
                  variant="primary"
                  className="justify-between"
                  disabled={busy === product.sku}
                  onClick={() => void buy(product.sku, creditQuantity)}
                  data-testid={`buy-${product.sku}`}
                >
                  <span>Buy {totalCredits.toLocaleString()} credits</span>
                  <span className="font-semibold">
                    {busy === product.sku ? (
                      <Loader2 size={13} className="animate-spin" />
                    ) : (
                      dollars(totalCents)
                    )}
                  </span>
                </Button>
              );
            })}
          </div>
        </div>
      ) : null}

      {!paidPlan ? (
        <p className="text-xs text-muted">
          Cloud credits and Always-On workspaces are available on Plus and Pro after upgrading.
        </p>
      ) : (
        <p className="text-[11px] text-faint">
          Monthly plan credits renew with your plan. Top-up credits never expire. Taxes and invoices
          are handled by Freemius.
        </p>
      )}
    </div>
  );
}
