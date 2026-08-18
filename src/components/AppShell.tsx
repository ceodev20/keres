import { NavLink, Outlet } from "react-router-dom";

import { useAppBootstrap } from "../hooks/useAppBootstrap";
import { useAppStore } from "../stores/appStore";
import { VersionBadge } from "./VersionBadge";

const NAV_ITEMS = [
  { to: "/", label: "Dashboard", end: true },
  { to: "/profiles", label: "Profiles", end: false },
  { to: "/runtimes", label: "Runtimes", end: false },
  { to: "/settings", label: "Settings", end: false },
];

export function AppShell() {
  useAppBootstrap();
  const error = useAppStore((state) => state.error);

  return (
    <div className="flex h-screen">
      <aside className="flex w-56 flex-col border-r border-slate-200 bg-white">
        <div className="flex h-14 items-center gap-2 border-b border-slate-200 px-4">
          <span className="h-3 w-3 rounded-full bg-indigo-600" aria-hidden="true" />
          <span className="text-lg font-semibold tracking-tight text-slate-900">Keres</span>
        </div>
        <nav className="flex-1 space-y-1 p-3">
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              className={({ isActive }) =>
                `block rounded-md px-3 py-2 text-sm font-medium transition-colors ${
                  isActive
                    ? "bg-indigo-50 text-indigo-700"
                    : "text-slate-600 hover:bg-slate-50 hover:text-slate-900"
                }`
              }
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
        {error ? (
          <div className="border-t border-slate-200 px-4 py-3">
            <p className="text-xs font-medium text-red-600" role="alert">
              {error}
            </p>
          </div>
        ) : null}
        <VersionBadge />
      </aside>
      <main className="flex-1 overflow-y-auto bg-slate-50">
        <div className="mx-auto max-w-3xl px-8 py-8">
          <Outlet />
        </div>
      </main>
    </div>
  );
}
