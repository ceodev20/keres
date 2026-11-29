import { useEffect, useState } from "react";
import { Link, NavLink, useLocation } from "react-router-dom";
import { Menu, X } from "lucide-react";
import { Brand } from "./Brand";

const links = [
  { to: "/desktop", label: "Desktop" },
  { to: "/developer", label: "Developers" },
  { to: "/developer/cli", label: "CLI" },
  { to: "/developer/sdk", label: "SDK" },
  { to: "/developer/playwright", label: "Playwright" },
  { to: "/developer/mcp", label: "Agents" },
];

export function SiteLayout({ children }: { children: React.ReactNode }) {
  const location = useLocation();
  const [open, setOpen] = useState(false);
  useEffect(() => setOpen(false), [location.pathname]);
  return (
    <div className="site">
      <header className="topbar">
        <div className="wrap topbar-inner">
          <a href="https://keresruntime.com/" aria-label="Keres home">
            <Brand />
          </a>
          <nav className={`nav${open ? " open" : ""}`} aria-label="Main navigation">
            <a href="https://app.keresruntime.com/">Mobile</a>
            {links.map((link) => (
              <NavLink
                key={link.to}
                to={link.to}
                end={link.to === "/developer"}
                className={({ isActive }) => (isActive ? "active" : "")}
              >
                {link.label}
              </NavLink>
            ))}
          </nav>
          <div className="nav-cta">
            <Link className="btn ghost sm" to="/mobile">
              Open Remote
            </Link>
            <Link className="btn primary sm" to="/desktop">
              Download
            </Link>
          </div>
          <button
            type="button"
            className="mobile-menu"
            aria-label={open ? "Close menu" : "Open menu"}
            aria-expanded={open}
            onClick={() => setOpen((value) => !value)}
          >
            {open ? <X size={18} /> : <Menu size={18} />}
          </button>
        </div>
      </header>
      {children}
      <footer className="footer">
        <div className="wrap footer-inner">
          <div>
            <Brand />
            <p style={{ marginTop: 10 }}>Local-first browser profiles, automation, and cloud.</p>
          </div>
          <div className="footer-links">
            <a href="https://keresruntime.com/desktop">Desktop</a>
            <a href="https://app.keresruntime.com/">Mobile</a>
            <a href="https://keresruntime.com/developer/cli">CLI</a>
            <a href="https://keresruntime.com/developer/sdk">SDK</a>
            <a href="https://keresruntime.com/developer/playwright">Playwright</a>
            <a href="https://keresruntime.com/developer/mcp">Agents</a>
            <a href="https://github.com/tunagy/keres-releases/releases" rel="noreferrer">
              Releases
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
