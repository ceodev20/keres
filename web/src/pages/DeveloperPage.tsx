import { ArrowRight, Bot, Webhook } from "lucide-react";
import { Link } from "react-router-dom";
import { SiteLayout } from "../components/SiteLayout";

const tools = [
  {
    to: "/developer/mcp",
    icon: <Bot size={21} />,
    title: "Keres MCP",
    body: "Connect Claude, Cursor, n8n, or any MCP client to a governed browser profile. Explicit permissions, safe tools, and human approval for sensitive actions.",
    label: "MCP setup",
  },
  {
    href: "https://docs.keresruntime.com#webhooks",
    icon: <Webhook size={21} />,
    title: "Keres Webhooks",
    body: "Send run results, watch matches, and alerts to n8n, Make, Zapier, or your own HTTP endpoint with JSON events.",
    label: "Webhook guide",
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
            Connect your agent.
            <br />
            <span className="grad">Send the results.</span>
          </h1>
          <p className="sub" style={{ maxWidth: 680 }}>
            Two focused ways to connect Keres to the tools you already use: MCP for AI agents and
            webhooks for finished work and alerts. Both run on the same local runtime and profiles.
          </p>
          <div className="hero-actions">
            <Link className="btn primary" to="/developer/mcp">
              MCP setup <ArrowRight size={14} />
            </Link>
            <a className="btn ghost" href="https://docs.keresruntime.com#webhooks">
              Webhook guide
            </a>
          </div>
        </div>
      </header>
      <section className="section tight">
        <div className="wrap">
          <div className="grid two">
            {tools.map((tool) => {
              const card = (
                <>
                  <div className="icon-box">{tool.icon}</div>
                  <h3>{tool.title}</h3>
                  <p>{tool.body}</p>
                  <div className="foot">
                    <span>{tool.label}</span>
                    <ArrowRight size={15} />
                  </div>
                </>
              );
              return "to" in tool && tool.to ? (
                <Link key={tool.title} to={tool.to} className="app-card dev-card">
                  {card}
                </Link>
              ) : (
                <a key={tool.title} href={tool.href} className="app-card dev-card">
                  {card}
                </a>
              );
            })}
          </div>
        </div>
      </section>
    </SiteLayout>
  );
}
