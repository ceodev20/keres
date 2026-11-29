import { useState } from "react";
import { CopyBlock } from "../components/CopyBlock";
import { SiteLayout } from "../components/SiteLayout";

function DevShell({ children, links }: { children: React.ReactNode; links: string[] }) {
  return (
    <SiteLayout>
      <div className="wrap dev-shell">
        <aside className="sidebar" aria-label="On this page">
          {links.map((link) => (
            <a key={link} href={`#${link.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`}>
              {link}
            </a>
          ))}
        </aside>
        <article className="doc">{children}</article>
      </div>
    </SiteLayout>
  );
}

function Lead({ title, body }: { title: string; body: string }) {
  return (
    <header style={{ paddingBottom: 6 }}>
      <p className="kicker">Developer documentation</p>
      <h1 style={{ marginTop: 10 }} className="title">
        {title}
      </h1>
      <p className="lede">{body}</p>
    </header>
  );
}

const cliSections = [
  "Install",
  "Sign in",
  "Profiles",
  "Sessions",
  "Tasks and schedules",
  "Cloud",
  "Backups",
  "Output",
];

export function CliPage() {
  return (
    <DevShell links={cliSections}>
      <Lead
        title="Keres CLI"
        body="One command line for the same Core the Desktop uses. Profiles, sessions, tasks, schedules, cloud, and backups — with copyable commands in the order you need them."
      />
      <div className="notice" style={{ marginTop: 22 }}>
        <div>
          <strong>One runtime.</strong> The CLI is another surface over the same profile store, task
          system, permission engine, and scheduler. It is not a second Keres.
        </div>
      </div>

      <h2 id="install">Install</h2>
      <p>
        Install Keres Desktop to get the full local runtime, or download the standalone CLI binary
        from the releases page. The executable is named <code>keres-cli</code> on Windows; after
        installation the command is <code>keres</code>.
      </p>
      <CopyBlock
        label="install"
        code={`# Download the latest standalone CLI from GitHub Releases
# https://github.com/tunagy/keres-releases/releases

keres --help
keres help cloud`}
      />

      <h2 id="sign-in">Sign in</h2>
      <p>
        Local workspace commands work without an account. Cloud and sync commands need a signed-in
        Keres account.
      </p>
      <CopyBlock
        label="authentication"
        code={`keres auth login --email you@example.com
keres auth status
keres auth devices
keres auth upgrade
keres auth logout`}
      />

      <h2 id="profiles">Profiles</h2>
      <p>
        A profile is a persistent browser environment. Create it with an engine and environment
        preset; Keres keeps the cookies and storage isolated.
      </p>
      <CopyBlock
        label="profiles"
        code={`keres profile list
keres profile create "Client A" --engine chromium --env private
keres profile create "Mobile" --device mobile --network socks5 \\
  --proxy-host 127.0.0.1 --proxy-port 1080
keres profile get "Client A"
keres profile open "Client A"
keres profile stop "Client A"
keres profile update "Client A" --rename "Client B" --engine gecko
keres profile export "Client A" --output client-a.kprofile
keres profile import client-a.kprofile --as "Client A"`}
      />
      <p>Shortcuts:</p>
      <CopyBlock
        label="shortcuts"
        code={`keres open "Client A"      # launch, creating if missing
keres run "Daily report"   # run a task or agent by name
keres stop "Client A"      # stop a profile, session, or runtime`}
      />

      <h2 id="sessions">Sessions and pages</h2>
      <CopyBlock
        label="sessions"
        code={`keres session list
keres session open --profile "Client A" --url https://example.com
keres session pages <SESSION_ID>
keres session page-new <SESSION_ID>
keres session page-close <SESSION_ID> <PAGE_ID>
keres session close <SESSION_ID>`}
      />

      <h2 id="tasks-and-schedules">Tasks and schedules</h2>
      <p>
        Schedules are wall-clock choices in an IANA timezone. The scheduler, not the device clock,
        owns the next occurrence.
      </p>
      <CopyBlock
        label="tasks"
        code={`keres task list
keres task get <TASK_ID>
keres task run <TASK_ID>
keres task pause <TASK_ID>
keres task resume <TASK_ID>
keres task cancel <TASK_ID>

keres run "Daily report"
keres cloud schedules
keres cloud jobs`}
      />
      <p>For a cloud schedule, use the authenticated escape hatch or the Keres Remote app:</p>
      <CopyBlock
        label="cloud schedule"
        code={`keres cloud api POST /v1/cloud/schedules/sync --body '{
  "taskId":"task_123",
  "taskName":"Daily report",
  "scheduleLabel":"Every day at 09:00",
  "profileGroupId":"profile_123",
  "recurrence":"daily",
  "periodMs":86400000,
  "runAtMs":1790000000000,
  "timezone":"America/Los_Angeles",
  "missedPolicy":"skip",
  "definition":{"kind":"daily","timezone":"America/Los_Angeles","hour":9,"minute":0},
  "alertPolicy":{
    "events":["failed","missed","needs_login","recovered"],
    "destinations":["keres_remote"],
    "autoArchive":"next_run"
  }
}'`}
      />

      <h2 id="cloud">Cloud</h2>
      <CopyBlock
        label="cloud"
        code={`keres cloud status
keres cloud enable --profile "Client A" --pack efficient
keres cloud sync --profile "Client A"
keres cloud disable
keres cloud remove
keres cloud run "Daily report" --profile "Client A"
keres cloud browser --profile "Client A"

keres cloud files list [docs]
keres cloud files upload report.pdf --path docs/report.pdf
keres cloud files download docs/report.pdf --output ./report.pdf
keres cloud files mkdir backups
keres cloud files delete docs/old.pdf
keres cloud files copy docs/a.pdf docs/b.pdf
keres cloud files move docs/b.pdf archive/b.pdf`}
      />
      <p>
        The <code>cloud api</code> escape hatch is limited to <code>/v1/cloud/</code> and keeps the
        account token in the Authorization header.
      </p>
      <CopyBlock
        label="cloud api"
        code={`keres cloud api GET /v1/cloud/usage
keres cloud api GET /v1/cloud/files?path=backups
keres cloud api POST /v1/cloud/jobs/<JOB_ID>/cancel`}
      />

      <h2 id="backups">Backups</h2>
      <CopyBlock
        label="backups"
        code={`keres backup list
keres backup create "Client A"
keres backup inspect <BACKUP_ID>
keres backup verify <BACKUP_ID>
keres backup restore <BACKUP_ID> --as "Client A restored"
keres profile export "Client A" --output client-a.kprofile`}
      />
      <p>
        Free accounts have a lifetime cap of three local backups. Pro removes the cap. Cloud backups
        live in Cloud Files and are Pro-only.
      </p>

      <h2 id="output">Output and exit codes</h2>
      <CopyBlock
        label="output"
        code={`keres profile list --output json
keres cloud status --output json
keres task run <TASK_ID> --yes
keres profile delete "Old" --dry-run`}
      />
      <table>
        <thead>
          <tr>
            <th>Flag</th>
            <th>Effect</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>
              <code>--output json</code>
            </td>
            <td>Machine-readable JSON envelope</td>
          </tr>
          <tr>
            <td>
              <code>--yes</code>
            </td>
            <td>Skip destructive confirmations</td>
          </tr>
          <tr>
            <td>
              <code>--dry-run</code>
            </td>
            <td>Show the plan without writing</td>
          </tr>
        </tbody>
      </table>
    </DevShell>
  );
}

export function SdkPage() {
  const [language, setLanguage] = useState<"js" | "py">("js");
  return (
    <DevShell links={["Install", "Connect", "Manage", "Cloud", "Errors"]}>
      <Lead
        title="Keres SDK"
        body="Two clients, deliberately separate: the local browser gateway for profiles and automation, and the cloud control plane for machines, schedules, files, and remote sessions."
      />
      <div className="inline" style={{ marginTop: 18 }}>
        <div className="tabs" role="tablist" aria-label="SDK language">
          <button
            type="button"
            className={language === "js" ? "active" : ""}
            onClick={() => setLanguage("js")}
            role="tab"
            aria-selected={language === "js"}
          >
            JavaScript / TypeScript
          </button>
          <button
            type="button"
            className={language === "py" ? "active" : ""}
            onClick={() => setLanguage("py")}
            role="tab"
            aria-selected={language === "py"}
          >
            Python
          </button>
        </div>
      </div>

      <h2 id="install">Install</h2>
      {language === "js" ? (
        <CopyBlock label="install" code={`npm install @keres/sdk`} />
      ) : (
        <CopyBlock label="install" code={`pip install keres-sdk`} />
      )}

      <h2 id="connect">Connect</h2>
      <p>
        Connect explicitly to one profile. Keres owns the runtime; the client attaches to a session
        and never adopts a desktop-user session silently.
      </p>
      {language === "js" ? (
        <>
          <CopyBlock
            label="connect"
            code={`import { keres } from "@keres/sdk";

const browser = await keres.connect({ profile: "Client A" });
const page = await browser.newPage();

await page.goto("https://example.com");
await page.getByRole("button", { name: "Sign in" }).click();
console.log(await page.title());

await browser.close(); // disconnects; the profile keeps running`}
          />
          <p>
            Endpoint and token resolve from <code>KERES_GATEWAY_ENDPOINT</code> and{" "}
            <code>KERES_GATEWAY_TOKEN</code>, or from the endpoint file published by the running
            Desktop app.
          </p>
        </>
      ) : (
        <>
          <CopyBlock
            label="connect"
            code={`from keres_sdk import keres

browser = keres.connect({"profile": "Client A"})
page = browser.new_page()

page.goto("https://example.com")
page.get_by_role("button", name="Sign in").click()
print(page.title())

browser.close()  # disconnects; the profile keeps running`}
          />
          <p>
            Async flavor: <code>from keres_sdk.async_api import keres</code>. The endpoint and token
            use the same environment variables and discovery file.
          </p>
        </>
      )}

      <h2 id="manage">Manage profiles and workflows</h2>
      {language === "js" ? (
        <CopyBlock
          label="management"
          code={`await keres.profiles.list();
await keres.profiles.create({ name: "Client A", engine: "chromium" });
await keres.profiles.launch("profile_123");
await keres.profiles.stop("profile_123");

await keres.sessions.list();
await keres.workflows.list();
await keres.workflows.replay({ recordingId: "hrec_123", profileId: "profile_123" });`}
        />
      ) : (
        <CopyBlock
          label="management"
          code={`print(keres.profiles.list())
keres.profiles.create({"name": "Client A", "engine": "chromium"})
keres.profiles.launch("Client A")

print(keres.sessions.list())
print(keres.workflows.list())
keres.workflows.replay({"recordingId": "hrec_123", "profile": "Client A"})`}
        />
      )}

      <h2 id="cloud">Keres Cloud</h2>
      <p>
        The cloud client uses the account control plane at <code>https://api.keresruntime.com</code>
        . Tokens stay in the Authorization header. Cloud is Pro-gated on the server.
      </p>
      {language === "js" ? (
        <CopyBlock
          label="cloud"
          code={`import { KeresCloudClient } from "@keres/sdk";

const cloud = new KeresCloudClient({
  token: process.env.KERES_CLOUD_TOKEN!,
});

const status = await cloud.status();

await cloud.syncSchedule({
  taskId: "task_123",
  taskName: "Daily report",
  scheduleLabel: "Every day at 09:00",
  profileGroupId: "profile_123",
  recurrence: "daily",
  periodMs: 86_400_000,
  runAtMs: Date.now() + 60_000,
  timezone: "America/Los_Angeles",
  missedPolicy: "skip",
  definition: { kind: "daily", timezone: "America/Los_Angeles", hour: 9, minute: 0 },
});

const login = await cloud.remoteLogin("cm_123", "profile_123");
console.log(login.viewUrl);`}
        />
      ) : (
        <CopyBlock
          label="cloud"
          code={`from keres_sdk import KeresCloudClient

cloud = KeresCloudClient()  # KERES_CLOUD_TOKEN

status = cloud.status()

cloud.sync_schedule({
    "taskId": "task_123",
    "taskName": "Daily report",
    "scheduleLabel": "Every day at 09:00",
    "profileGroupId": "profile_123",
    "recurrence": "daily",
    "periodMs": 86_400_000,
    "runAtMs": 0,
    "timezone": "America/Los_Angeles",
    "missedPolicy": "skip",
    "definition": {"kind": "daily", "timezone": "America/Los_Angeles", "hour": 9, "minute": 0},
})

login = cloud.remote_login("cm_123", "profile_123")
print(login["viewUrl"])`}
        />
      )}

      <h2 id="errors">Errors</h2>
      <p>
        Errors keep Keres&apos; structured code while following familiar browser-automation names.
        Timeouts are <code>TimeoutError</code>; unsupported engine operations are{" "}
        <code>UnsupportedCapabilityError</code>; permission denials name the tool and profile.
      </p>
      <CopyBlock
        label="errors"
        code={`try {
  await page.goto("https://example.com", { timeout: 5000 });
} catch (error) {
  console.log(error.code); // e.g. NAVIGATION_TIMEOUT
}`}
      />
    </DevShell>
  );
}

export function PlaywrightPage() {
  return (
    <DevShell links={["Two paths", "Stock Playwright", "Keres SDK", "Rules"]}>
      <Lead
        title="Keres Playwright"
        body="Use stock Playwright or the Keres SDK against the same governed runtime. Profiles are explicit, the access preset applies, and Keres owns the browser lifecycle."
      />

      <h2 id="two-paths">Two paths, one runtime</h2>
      <div className="grid two" style={{ marginTop: 16 }}>
        <div className="card pad">
          <span className="badge">Stock Playwright</span>
          <h3 style={{ marginTop: 12 }}>Connect to /playwright</h3>
          <p style={{ marginTop: 6, color: "var(--muted)", lineHeight: 1.6 }}>
            Keres speaks Playwright&apos;s client/server protocol on the same loopback port as the
            gateway. The profile travels in the query string.
          </p>
        </div>
        <div className="card pad">
          <span className="badge green">Keres SDK</span>
          <h3 style={{ marginTop: 12 }}>Use the native client</h3>
          <p style={{ marginTop: 6, color: "var(--muted)", lineHeight: 1.6 }}>
            <code>@keres/sdk</code> exposes a Playwright-shaped API without requiring a stock
            Playwright client.
          </p>
        </div>
      </div>

      <h2 id="stock-playwright">Stock Playwright</h2>
      <CopyBlock
        label="playwright"
        code={`import { chromium } from "playwright";

const browser = await chromium.connect(
  "ws://127.0.0.1:9379/playwright?profile=my-profile",
  { headers: { Authorization: \`Bearer \${token}\` } },
);

const page = await browser.contexts()[0].newPage();
await page.goto("https://example.com");
await page.getByRole("button", { name: "Sign in" }).click();`}
      />
      <p>
        The endpoint is on the same loopback port as the Keres gateway (default 9379). The bearer
        token comes from Keres Settings → Developer automation. The profile is required.
      </p>

      <h2 id="keres-sdk">Keres SDK</h2>
      <CopyBlock
        label="sdk"
        code={`npm install @keres/sdk

import { keres } from "@keres/sdk";
const browser = await keres.connect({ profile: "my-profile" });`}
      />
      <p>
        <code>@keres/playwright</code> is a deprecated shim. It re-exports <code>@keres/sdk</code>{" "}
        with a warning; new code should import the SDK directly.
      </p>

      <h2 id="rules">What is refused</h2>
      <ul>
        <li>
          <code>browserType.launch*</code> — Keres owns runtime lifecycle.
        </li>
        <li>
          <code>browserType.connectOverCDP</code> — the profile is the context; do not attach
          arbitrary browsers.
        </li>
        <li>
          <code>browser.newContext()</code> — a Keres profile already is a context.
        </li>
        <li>
          <code>browser.close()</code> and <code>playwright.request</code> — closing disconnects,
          not kills; request is out of scope.
        </li>
      </ul>
      <div className="notice warn" style={{ marginTop: 18 }}>
        <div>
          This page documents local Playwright compatibility. Keres Remote uses the secured noVNC
          cloud browser; direct cloud CDP/BiDi attachment is not enabled in this build.
        </div>
      </div>
    </DevShell>
  );
}

export function McpPage() {
  return (
    <DevShell links={["What it is", "Enable", "Claude", "n8n", "Cursor", "Tools", "Security"]}>
      <Lead
        title="Keres Agent Bridge"
        body="MCP for Claude, n8n, Cursor, and any agent that speaks the Model Context Protocol. The agent gets governed browser tools — never a backdoor into the runtime."
      />

      <h2 id="what-it-is">What it is</h2>
      <p>
        Keres exposes a local MCP server over Streamable HTTP. Every tool goes through the same
        automation API and permission engine as the Desktop and SDK. The access preset caps which
        tools are listed and callable.
      </p>
      <div className="grid three" style={{ marginTop: 16 }}>
        <div className="card pad">
          <span className="badge">Safe</span>
          <p style={{ marginTop: 10 }}>
            <code>browser_sessions</code>, <code>browser_pages</code>, <code>browser_snapshot</code>
            , <code>browser_screenshot</code>.
          </p>
        </div>
        <div className="card pad">
          <span className="badge amber">Standard</span>
          <p style={{ marginTop: 10 }}>
            <code>browser_navigate</code>, <code>browser_click</code>, <code>browser_type</code>,{" "}
            <code>browser_open</code>, <code>browser_close</code>.
          </p>
        </div>
        <div className="card pad">
          <span className="badge red">Advanced</span>
          <p style={{ marginTop: 10 }}>
            <code>browser_evaluate</code>, cookies/storage/inspection tools, and privileged profile
            lifecycle tools.
          </p>
        </div>
      </div>

      <h2 id="enable">Enable AI access</h2>
      <p>
        Open Keres Desktop → Settings → AI access (MCP). Enable the server, choose an access preset,
        then copy the setup prompt or the JSON config. The token belongs to this machine; treat it
        like a password.
      </p>
      <CopyBlock
        label="mcp config"
        code={`{
  "mcpServers": {
    "keres": {
      "url": "http://127.0.0.1:9378/mcp",
      "headers": {
        "Authorization": "Bearer PASTE-YOUR-TOKEN-HERE"
      }
    }
  }
}`}
      />

      <h2 id="claude">Claude Desktop</h2>
      <p>
        Add the server to Claude&apos;s MCP configuration using the Streamable HTTP transport and
        the generated bearer token. Restart Claude after saving. Ask it to list Keres tools as a
        connection check.
      </p>

      <h2 id="n8n">n8n</h2>
      <p>
        Create an MCP Client node, choose HTTP/Streamable HTTP, and point it at the same server URL.
        Add the Authorization header. Keep workflows inside the access preset you chose.
      </p>

      <h2 id="cursor">Cursor and other agents</h2>
      <p>
        Any client that supports remote MCP servers can use the URL + bearer header. Avoid putting
        the token in a shared repository or a screenshot.
      </p>

      <h2 id="tools">Tool lifecycle</h2>
      <CopyBlock
        label="tools"
        code={`launch_profile({ profile: "research" })
navigate({ sessionId, url: "https://example.com/pricing" })
snapshot({ sessionId })
screenshot({ sessionId, fullPage: true })
close_session({ sessionId })`}
      />

      <h2 id="security">Security</h2>
      <ul>
        <li>The MCP server binds to localhost, not the public internet.</li>
        <li>Every tool is permission-checked; the preset is a ceiling, not a suggestion.</li>
        <li>Cookies, tokens, and passwords are never returned unless explicitly authorized.</li>
        <li>Cloud control-plane calls are not proxied through MCP.</li>
      </ul>
    </DevShell>
  );
}
