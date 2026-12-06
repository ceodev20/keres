import {
  ArrowRight,
  Bot,
  Code2,
  Download,
  Globe2,
  MonitorSmartphone,
  Smartphone,
  TerminalSquare,
} from "lucide-react";
import { Link } from "react-router-dom";
import { SiteLayout } from "../components/SiteLayout";

function AppCard({
  icon,
  title,
  body,
  to,
  label,
  kind = "app",
  phone = false,
}: {
  icon: React.ReactNode;
  title: string;
  body: string;
  to: string;
  label: string;
  kind?: "app" | "dev";
  phone?: boolean;
}) {
  return (
    <Link to={to} className={`app-card ${kind === "dev" ? "dev-card" : "mobile-card"}`}>
      <div className="icon-box">{icon}</div>
      <h3>{title}</h3>
      <p>{body}</p>
      <div className="foot">
        <span>{label}</span>
        <ArrowRight size={15} />
      </div>
      {phone ? (
        <div className="phone-frame" aria-hidden="true">
          <div className="phone-screen">
            <div className="phone-line brand" />
            <div className="phone-line" style={{ width: "72%" }} />
            <div className="phone-line" style={{ width: "48%" }} />
            <div className="phone-tile" />
            <div className="phone-tile" />
            <div className="phone-tile" />
          </div>
        </div>
      ) : null}
    </Link>
  );
}

export function HubPage() {
  return (
    <SiteLayout>
      <header className="hero">
        <div className="wrap">
          <span className="eyebrow">
            <span className="dot" /> Keres, everywhere
          </span>
          <h1>
            One browser.
            <br />
            <span className="grad">Every surface.</span>
          </h1>
          <p className="sub">
            Control a cloud browser from your phone, get the alerts that need you, and keep every
            schedule in reach. Or build with the same profiles through the CLI, SDK, Playwright, and
            agent tools.
          </p>
          <div className="hero-actions">
            <Link className="btn primary" to="/mobile">
              <Smartphone size={15} /> Open Keres Remote
            </Link>
            <Link className="btn ghost" to="/desktop">
              <Download size={15} /> Download Keres
            </Link>
          </div>
          <div className="hero-proof">
            <span>Mobile PWA</span>
            <span>Local-first</span>
            <span>Chromium + Gecko</span>
            <span>Native MCP</span>
          </div>
        </div>
      </header>

      <section className="section">
        <div className="wrap">
          <div className="section-head">
            <div>
              <p className="kicker">Apps for people</p>
              <h2 className="title">Pick up where Keres left off.</h2>
              <p className="lede">
                The mobile app is a remote control and alert center. The desktop app is the full
                browser and profile workspace.
              </p>
            </div>
          </div>
          <div className="grid two">
            <AppCard
              icon={<Smartphone size={22} />}
              title="Keres Remote"
              body="A native-feeling PWA for your cloud browser, schedules, alerts, and Cloud Files. Install it from your phone browser."
              to="/mobile"
              label="Mobile PWA · install"
              phone
            />
            <AppCard
              icon={<MonitorSmartphone size={22} />}
              title="Keres Desktop"
              body="The complete local browser workspace: isolated profiles, Chromium and Gecko, automation, and scheduled work."
              to="/desktop"
              label="Windows · macOS · Linux"
            />
          </div>
        </div>
      </section>

      <section className="section tight">
        <div className="wrap">
          <div className="section-head">
            <div>
              <p className="kicker">Tools for developers</p>
              <h2 className="title">One runtime. Your language.</h2>
              <p className="lede">
                Every developer surface talks to the same Keres Core. No second browser, no second
                profile store, no hidden runtime.
              </p>
            </div>
            <Link className="btn ghost sm" to="/cli">
              Start with the CLI <ArrowRight size={14} />
            </Link>
          </div>
          <div className="grid two">
            <AppCard
              icon={<TerminalSquare size={22} />}
              title="Keres CLI"
              body="Create profiles, run tasks, manage schedules, and inspect Cloud Files from a terminal. Every command is copyable."
              to="/cli"
              label="Command reference"
              kind="dev"
            />
            <AppCard
              icon={<Code2 size={22} />}
              title="Keres SDK"
              body="Drive local profiles from JavaScript or Python, and manage Keres Cloud from the same typed client surface."
              to="/sdk"
              label="JavaScript · Python"
              kind="dev"
            />
            <AppCard
              icon={<Globe2 size={22} />}
              title="Keres Playwright"
              body="Use a stock Playwright client or the Keres SDK against the same governed runtime. Profiles stay explicit."
              to="/playwright"
              label="Protocol + compatibility"
              kind="dev"
            />
            <AppCard
              icon={<Bot size={22} />}
              title="Keres Agent Bridge"
              body="MCP for Claude, n8n, Cursor, and any agent. Safe tools, explicit permissions, and the same automation API."
              to="/mcp"
              label="MCP setup"
              kind="dev"
            />
          </div>
        </div>
      </section>

      <section className="section tight">
        <div className="wrap">
          <div className="card pad split">
            <div>
              <p className="kicker">Simple on the surface</p>
              <h2 className="title" style={{ marginTop: 12 }}>
                The controls you need. Nothing you don&apos;t.
              </h2>
              <p className="lede">
                Keres Remote uses smart defaults: alerts for failures, missed runs, and logins that
                need you — not noise for every successful run. Alerts follow runs, so
                yesterday&apos;s error cannot be mistaken for today&apos;s.
              </p>
              <div className="inline" style={{ marginTop: 18 }}>
                <Link className="btn primary sm" to="/mobile">
                  Open Keres Remote
                </Link>
                <Link className="btn ghost sm" to="/mobile/settings">
                  Remote settings
                </Link>
              </div>
            </div>
            <div className="panel">
              <div className="badge green">Run-scoped alerts</div>
              <div style={{ marginTop: 14 }} className="list">
                <div className="row-card">
                  <span className="icon">
                    <span className="status-dot on" />
                  </span>
                  <div className="body">
                    <div className="name">Daily report</div>
                    <div className="meta">Next run in 3h 12m · Keres Remote on</div>
                  </div>
                  <span className="badge green">Ready</span>
                </div>
                <div className="row-card">
                  <span className="icon">
                    <span className="status-dot warn" />
                  </span>
                  <div className="body">
                    <div className="name">Run #12 needs a login</div>
                    <div className="meta">Archives when run #13 starts</div>
                  </div>
                  <span className="badge amber">Review</span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>
    </SiteLayout>
  );
}
