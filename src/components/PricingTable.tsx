import { Check, Minus } from "lucide-react";

import { PLUS_PRICE, PRICING_ROWS, PRO_PRICE } from "../lib/pricing";

/**
 * Guest / Free / Plus / Pro contract, rendered from the shared pricing
 * constant. Shown on the account card so the plan is never a mystery.
 */
export function PricingTable() {
  return (
    <div className="space-y-2" data-testid="pricing-table">
      <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">
        Guest · Free · Plus {PLUS_PRICE} · Pro {PRO_PRICE}
      </h3>
      <table className="w-full text-xs">
        <thead>
          <tr className="text-left text-faint">
            <th className="py-1 pr-2 font-medium">Feature</th>
            <th className="w-16 py-1 pr-2 font-medium">Guest</th>
            <th className="w-16 py-1 pr-2 font-medium">Free</th>
            <th className="w-20 py-1 pr-2 font-medium">Plus</th>
            <th className="w-20 py-1 font-medium">Pro</th>
          </tr>
        </thead>
        <tbody>
          {PRICING_ROWS.map((row) => (
            <tr key={row.feature} className="border-t border-line/60">
              <td className="py-1 pr-2 text-text">{row.feature}</td>
              <td className="py-1 pr-2 text-muted">
                <Cell value={row.guest ?? "—"} />
              </td>
              <td className="py-1 pr-2 text-muted">
                <Cell value={row.free} />
              </td>
              <td className="py-1 pr-2 text-muted">
                <Cell value={row.plus} />
              </td>
              <td className="py-1 text-muted">
                <Cell value={row.pro} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Cell({ value }: { value: string }) {
  if (value === "Yes") {
    return <Check size={12} aria-label="included" className="text-success-strong" />;
  }
  if (value === "—") {
    return <Minus size={12} aria-label="not included" className="text-faint" />;
  }
  return <span>{value}</span>;
}
