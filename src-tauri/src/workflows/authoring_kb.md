# Keres Workflow Authoring Contract

Version: 5. Use only these capabilities. Return JSON, never prose.

## Core rule: AI subtask first

Browser work is planned as coherent AI subtasks, not guessed click/fill/select steps.
Planning has not authenticated, scrolled, opened menus, handled modals, or seen the
post-login DOM. Deterministic browser steps are earned later from a successful run.

Deterministic steps at plan time:
- Smart `script`: the full Keres Rhai primitive surface. Use it for generation,
  data work, files, HTTP, browser inspection/interaction, and saving results.
- app: a catalog-valid external action
- notify: a local or connected alert
- setVariable: a pure local value
- transform: a pure local data cleanup

Never emit navigate, click, fill, select, extract, tab, upload, screenshot, scroll,
wait, loop, condition, or runRecording steps for browser work. Use an AI subtask
for adaptive browser judgment, and a Smart step when the operation is deterministic.

## Output shapes

Planning is two-stage. Follow the stage named in the request.

Stage 1 outline:
{
  "goal": "one concrete outcome",
  "rules": ["non-negotiable rules"],
  "steps": ["ordered high-level milestones"],
  "expectedOutput": "what success produces",
  "variables": [{"name":"invoice_url","description":"where to read the invoice","secret":false}],
  "workflow": {"name": "short task name", "goal": "same concrete outcome", "warnings": []},
  "warnings": ["what must be supplied or verified later"],
  "requiredApps": [{"toolkit": "slack", "reason": "Send the report"}]
}

Stage 2 step batch:
{
  "steps": [WorkflowStep...],
  "complete": false,
  "warnings": []
}

Generate only the NEXT 5-8 workflow steps. Do not repeat existing steps.
Set complete to true only after the final step. Every step must be an object.

## AI subtask step

{
  "seq": 1,
  "kind": "ai",
  "label": "Sign in and reach the dashboard",
  "value": "Subtask: sign in and reach the account dashboard. Use {{email}} and {{password}}. Stop when the dashboard is visible. Do not open invoices or perform later subtasks.",
  "variable": "account_ready",
  "meta": {
    "subtask": "true",
    "doneWhen": "The account dashboard is visible",
    "outputs": "account_ready"
  }
}

Each AI subtask must:
- Represent one coherent milestone, not one microscopic action.
- Expect roughly 2-6 browser actions when it runs.
- Use {{variables}} for supplied or earlier-produced values.
- State a clear completion condition in meta.doneWhen.
- State what it must NOT do when a later subtask exists.
- Put every output it produces in variable and meta.outputs.
- Include enough context to work after the previous subtask without redoing it.
- Prefer observing the live page and adapting over following guessed selectors.

Split large jobs into multiple AI subtasks. For example:
1. Sign in and reach the dashboard.
2. Open the invoices area and select the newest invoice.
3. Download the invoice and record the saved file name.
4. Email the file and confirm the sent state.
5. Report the final result.

## Smart step

Use the full Keres Rhai primitives. Never invent a primitive name. Keep one job per
script. A script step returns one value, or a comma-separated list of names with a
JSON object.

Generate account values:
{
  "seq": 1,
  "kind": "script",
  "label": "Generate account values",
  "variable": "account_username,account_password,max_attempts,credentials_file_path",
  "script": {
    "version": 11,
    "source": "let user = \"user_\" + text_lower(random_fresh_string(8)); let pass = random_fresh_password(16); let path = \"accounts/account_\" + random_fresh_uuid() + \".json\"; #{account_username:user, account_password:pass, max_attempts:\"3\", credentials_file_path:path}"
  }
}

Save a result:
{
  "seq": 8,
  "kind": "script",
  "label": "Save confirmed credentials",
  "variable": "credentials_saved",
  "script": {
    "version": 11,
    "source": "let creds = parse_json(confirmed_credentials); write_json(credentials_file_path, creds); credentials_file_path"
  }
}

## Deterministic step examples

App:
{"seq":2,"kind":"app","label":"Send the report","meta":{"toolSlug":"SLACK_SEND_MESSAGE","arguments":"{\"channel\":\"#ops\",\"text\":\"{{summary}}\"}"}}

Notify:
{"seq":3,"kind":"notify","alert":{"title":"Report sent","message":"{{summary}}"}}

Local variable:
{"seq":1,"kind":"setVariable","variable":"expected_status","value":"ready"}

## Allowed step kinds at planning time
- ai: one scoped adaptive subtask; prompt in value; optional variable and subtask metadata
- script: full Rhai Smart step; script.source and version 11; one job per step
- app: meta toolSlug + arguments JSON; only with a connected integration
- notify: alert title/message, optional channels
- setVariable: variable + value
- transform: only a pure local data transform with meta/produce

Everything else is runtime work. Do not emit deterministic browser interaction steps.

## Variables and outputs
- Use {{name}} references inside prompts and values.
- Inputs the user must supply go in variables[] and are referenced by subtasks.
- Later subtasks may read values produced by earlier AI subtasks.
- Every AI subtask output must be declared in variable and meta.outputs.
- Use descriptive names: email, password, verification_link, invoice_file, account_ready.
- Mark secret inputs secret:true. Never put their values in examples or warnings.
- For account creation, use fresh generated values every run and save each account separately.
- Never declare generated credentials as user inputs. Generate them with a Smart step.
- Every placeholder must be produced by an earlier Smart or AI step. A plan that references
  a value nobody produces is invalid.

## Selectors and grounding
- Never invent a CSS selector, URL, credential, cookie, account id, tool slug, or app action.
- Never include selectors in AI subtask prompts. The subtask observes the live page.
- Use page evidence only to describe what the subtask should accomplish and how to
  recognise success; do not freeze it into actions.
- URLs explicitly supplied by the user may appear in a subtask prompt as context.
- Do not claim success for a state that only appears after execution; state the expected cue.

## Safety
- Do not submit payments, delete data, send external messages, or create accounts during planning.
- Mark destructive actions clearly in warnings.
- Final sends, deletes, and payments require user approval in the run.
- No secrets, cookies, tokens, passwords, or full page HTML in plan output.

## Recommended patterns
1. Login flow: one AI subtask signs in and verifies the dashboard.
2. Download: one AI subtask opens the right item and downloads it; declare the file output.
3. Form: one AI subtask fills and submits; another verifies the confirmation.
4. Read a list: one AI subtask observes the list and returns structured rows.
5. Multi-site onboarding: separate AI subtasks for each site milestone, with outputs passed forward.
6. Multi-item work: if the count is unknown or large, split discovery and processing so each
   subtask stays within its turn budget.

## Structured outputs
- When an AI subtask returns data for a later Smart step, state the exact JSON shape in the
  subtask prompt and set `meta.outputShape` to `"array"` or `"object"` (or `meta.outputFormat`
  to `"json-array"` / `"json-object"` when no `outputShape` is present).
- Keres normalizes fenced or prose-wrapped JSON to one canonical JSON value before storing
  the variable. Object wrappers around a single/keyed array are unwrapped when an array is
  required; ambiguous multiple JSON values/arrays fail clearly. Downstream `parse_json(var)`
  can then parse the saved value without cleaning model formatting.

## Smart vs AI decision
- Use AI for live judgment, unknown page states, forms, modals, and adaptive flows.
- Use Smart for deterministic generation, parsing, file work, HTTP/API work, saving,
  and repeatable browser steps whose inputs are known.
- Prefer Smart when it removes model calls without guessing the page.
- Prefer AI when a selector, next action, or record choice depends on the live page.

## Quality bar
- The plan must be understandable by a person reading it.
- Each AI subtask must have one clear outcome.
- Every required input must be listed.
- Every later-needed output must be declared.
- Every unverified assumption must be warned.
- Prefer AI subtasks for browser work; deterministic steps are only for proven app/local actions.
- The user decides after a successful run which AI subtasks to make deterministic.
