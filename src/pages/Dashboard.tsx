import { useAppStore } from "../stores/appStore";
import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";

function Card({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="rounded-lg border border-slate-200 bg-white p-5 shadow-sm">
      <h2 className="mb-3 text-sm font-semibold uppercase tracking-wide text-slate-500">{title}</h2>
      {children}
    </section>
  );
}

export function Dashboard() {
  const { appInfo, health, paths, loading, error, load } = useAppStore();

  if (loading && appInfo === null) {
    return <LoadingState label="Loading Keres..." />;
  }
  if (error && appInfo === null) {
    return <ErrorState message={error} onRetry={() => void load()} />;
  }
  if (appInfo === null) {
    return <EmptyState title="No application information" />;
  }

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold text-slate-900">Dashboard</h1>
        <p className="text-sm text-slate-500">
          Keres foundation status. Browser functionality arrives in later stages.
        </p>
      </header>

      <Card title="Application">
        <dl className="grid grid-cols-2 gap-3 text-sm">
          <div>
            <dt className="text-slate-500">Name</dt>
            <dd className="font-medium text-slate-900">{appInfo.name}</dd>
          </div>
          <div>
            <dt className="text-slate-500">Version</dt>
            <dd className="font-medium text-slate-900">{appInfo.version}</dd>
          </div>
          <div>
            <dt className="text-slate-500">Runtime status</dt>
            <dd className="font-medium text-emerald-600">{health?.status ?? "unknown"}</dd>
          </div>
          <div>
            <dt className="text-slate-500">Uptime</dt>
            <dd className="font-medium text-slate-900">
              {health ? `${(health.startedAtMs / 1000).toFixed(1)}s` : "unknown"}
            </dd>
          </div>
        </dl>
      </Card>

      <Card title="Platform">
        <dl className="grid grid-cols-3 gap-3 text-sm">
          <div>
            <dt className="text-slate-500">Operating system</dt>
            <dd className="font-medium text-slate-900">{appInfo.platform.os}</dd>
          </div>
          <div>
            <dt className="text-slate-500">Architecture</dt>
            <dd className="font-medium text-slate-900">{appInfo.platform.arch}</dd>
          </div>
          <div>
            <dt className="text-slate-500">Family</dt>
            <dd className="font-medium text-slate-900">{appInfo.platform.family}</dd>
          </div>
        </dl>
      </Card>

      <Card title="Storage">
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-slate-200 text-left text-slate-500">
              <th className="py-2 pr-4 font-medium">Location</th>
              <th className="py-2 pr-4 font-medium">Path</th>
              <th className="py-2 font-medium">Exists</th>
            </tr>
          </thead>
          <tbody>
            {paths.map((path) => (
              <tr key={path.name} className="border-b border-slate-100">
                <td className="py-2 pr-4 font-medium text-slate-700">{path.name}</td>
                <td className="py-2 pr-4 font-mono text-xs text-slate-600" title={path.path}>
                  {path.path}
                </td>
                <td className="py-2">
                  <span
                    className={`inline-block rounded-full px-2 py-0.5 text-xs font-medium ${
                      path.exists ? "bg-emerald-50 text-emerald-700" : "bg-slate-100 text-slate-500"
                    }`}
                  >
                    {path.exists ? "yes" : "no"}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>
    </div>
  );
}
