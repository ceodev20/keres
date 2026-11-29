export interface DescribeTemplate {
  id: string;
  title: string;
  description: string;
  prompt: string;
}

/** Agency-first starting points for "Describe it". The user edits the prompt;
 * these are not hidden automations or vendor claims. */
export const DESCRIBE_TEMPLATES: DescribeTemplate[] = [
  {
    id: "collect-list",
    title: "Collect a list",
    description: "Titles, links, or prices into a spreadsheet.",
    prompt:
      "Go to [paste the page URL] and collect every item's title, link, and price into a CSV file. Save it in Files.",
  },
  {
    id: "watch-price",
    title: "Watch a price",
    description: "Tell me when something drops below a limit.",
    prompt:
      "Open [paste the product URL], read the current price, and email me at [your email] if it is below $[amount].",
  },
  {
    id: "download-invoice",
    title: "Download an invoice",
    description: "Newest invoice downloaded and sent to me.",
    prompt:
      "Sign in to [site], open Invoices, download the newest invoice PDF, and email it to [your email].",
  },
  {
    id: "summarize-send",
    title: "Summarize and send",
    description: "Read a page, summarize it, then email or Slack it.",
    prompt:
      "Open [paste the page URL], summarize the most important points in five bullets, and send the summary to [your email].",
  },
  {
    id: "check-changes",
    title: "Check for changes",
    description: "Tell me what changed since the last run.",
    prompt:
      "Visit [paste the page URL], remember the main content, and tell me what changed since the last time this ran.",
  },
  {
    id: "fill-form",
    title: "Fill a form",
    description: "Enter the same details and submit.",
    prompt: "Open [form URL], fill the form with these details: [list the values], and submit it.",
  },
];
