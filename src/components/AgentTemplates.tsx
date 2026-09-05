import type { McpAccessPreset } from "../types";

/**
 * One-click goal templates (ADR-027 UX defriction).
 *
 * "Choose, don't configure": each template seeds the automation name, the
 * permission preset, and the first goal — including the proven emailnator →
 * nairaland registration flow. The user still reviews everything in the
 * wizard; nothing runs without their confirmation.
 */
export interface GoalTemplate {
  id: string;
  title: string;
  description: string;
  name: string;
  preset: McpAccessPreset;
  goal: string;
}

export const GOAL_TEMPLATES: GoalTemplate[] = [
  {
    id: "forum-registration",
    title: "Forum registration",
    description: "Temp email → register → confirm → save credentials.",
    name: "Forum registration",
    preset: "fully_automate",
    goal: "Open emailnator.com in one tab. Select ONLY the googlemail.com domain (uncheck Domain, +Gmail and .Gmail if set), then click Generate New so you get a FRESH address — never reuse a previous run's address. Copy the generated address exactly as displayed (never type a custom address). Open nairaland.com in a second tab and register a new account: fill EVERY required field (invent a unique username and a strong password, use the fresh temporary email), submit, and confirm the page shows success rather than an error. Then read the confirmation email in the emailnator tab, open the confirmation link, and save the registered username and credentials. Finish with a short summary of the account created.",
  },
  {
    id: "inbox-triage",
    title: "Inbox triage",
    description: "Check unread messages and summarize what needs you.",
    name: "Inbox triage",
    preset: "browse_and_interact",
    goal: "Open the inbox, list unread conversations, and summarize the new messages that need my attention. Draft replies where the intent is clear, but do not send anything without my approval.",
  },
  {
    id: "price-watch",
    title: "Price watcher",
    description: "Check a product page and report the current price.",
    name: "Price watcher",
    preset: "observe_only",
    goal: "Open the product page, read the current price and availability, and report them back. Do not add anything to a cart or submit any form.",
  },
];

export function GoalTemplatePicker({ onPick }: { onPick: (template: GoalTemplate) => void }) {
  return (
    <div data-testid="goal-templates">
      <p className="mb-1 text-xs font-medium text-muted">Start from a template</p>
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        {GOAL_TEMPLATES.map((template) => (
          <button
            key={template.id}
            type="button"
            onClick={() => onPick(template)}
            className="rounded-xl border border-line bg-surface p-3 text-left transition-all hover:border-brand-500/40 hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
            data-testid={`goal-template-${template.id}`}
          >
            <p className="text-sm font-medium text-text">{template.title}</p>
            <p className="mt-0.5 text-xs text-muted">{template.description}</p>
          </button>
        ))}
      </div>
    </div>
  );
}
