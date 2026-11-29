import { ArrowRight, Bot, Code2, Globe2, TerminalSquare } from "lucide-react";
import { Link } from "react-router-dom";
import { SiteLayout } from "../components/SiteLayout";

const tools = [
  {
    to: "/developer/cli",
    icon: <TerminalSquare size={21} />,
    title: "Keres CLI",
    body: "Install, authenticate, run profiles, manage schedules, and inspect Cloud Files from a terminal.",
    label: "Command reference",
  },
  {
    to: "/developer/sdk",
    icon: <Code2 size={21} />,
    title: "Keres SDK",
    body: "Drive local profiles from JavaScript or Python, and manage Keres Cloud with typed clients.",
    label: "JavaScript + Python",
  },
  {
    to: "/developer/playwright",
    icon: <Globe2 size={21} />,
    title: "Keres Playwright",
    body: "Use stock Playwright or the Keres SDK against one governed runtime. Profiles stay explicit.",
    label: "Protocol + compatibility",
  },
  {
    to: "/developer/mcp",
    icon: <Bot size={21} />,
    title: "Keres Agent Bridge",
    body: "MCP for Claude, n8n, Cursor, and any agent. Safe tools, explicit permissions.",
    label: "Agent setup",
  },
];

export function DeveloperPage() {
  return (
    <SiteLayout>
      <header className="dev-hero">
        <div className="wrap">
          <span className="eyebrow">
            <span className="dot" /> Developers
          </span>
          <h1>
            Script the browser.
            <br />
            <span className="grad">Keep the profiles.</span>
          </h1>
          <p className="sub" style={{ maxWidth: 680 }}>
            One runtime, one profile store, one permission engine. The CLI, SDK, Playwright bridge,
            and Agent Bridge are surfaces over the same Keres Core.
          </p>
          <div className="hero-actions">
            <Link className="btn primary" to="/developer/cli">
              Start with the CLI <ArrowRight size={14} />
            </Link>
            <Link className="btn ghost" to="/developer/sdk">
              Explore the SDK
            </Link>
          </div>
        </div>
      </header>
      <section className="section tight">
        <div className="wrap">
          <div className="grid two">
            {tools.map((tool) => (
              <Link key={tool.to} to={tool.to} className="app-card dev-card">
                <div className="icon-box">{tool.icon}</div>
                <h3>{tool.title}</h3>
                <p>{tool.body}</p>
                <div className="foot">
                  <span>{tool.label}</span>
                  <ArrowRight size={15} />
                </div>
              </Link>
            ))}
          </div>
        </div>
      </section>
    </SiteLayout>
  );
}
