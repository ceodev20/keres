const TOOL_LABELS: Record<string, string> = {
  navigate: "Opening a page",
  wait_for_load: "Waiting for the page",
  snapshot: "Looking at the page",
  screenshot: "Taking a screenshot",
  find: "Finding the control",
  click: "Clicking",
  double_click: "Double-clicking",
  fill: "Typing",
  press_key: "Pressing a key",
  select_option: "Choosing an option",
  scroll: "Scrolling",
  hover: "Hovering",
  open_tab: "Opening a tab",
  switch_tab: "Switching tabs",
  list_tabs: "Checking open tabs",
  close_tab: "Closing a tab",
  get_text: "Reading the page",
  get_attribute: "Reading an attribute",
  get_html: "Reading the page",
  evaluate: "Inspecting the page",
  wait: "Waiting",
  upload_file: "Attaching a file",
  read_file: "Reading a file",
  write_file: "Saving a file",
  list_files: "Listing files",
  read_table: "Reading a table",
  write_table: "Saving a table",
  composio_list_tools: "Checking connected apps",
  composio_execute: "Using a connected app",
  finish: "Finishing",
};

/** Plain-language label for an agent tool call. */
export function toolLabel(tool: string): string {
  const known = TOOL_LABELS[tool];
  if (known) return known;
  return tool.replace(/[_-]+/g, " ").replace(/\b\w/g, (character) => character.toUpperCase());
}
