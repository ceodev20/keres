import { useAppStore } from "../stores/appStore";

export function VersionBadge() {
  const appInfo = useAppStore((state) => state.appInfo);

  return (
    <div className="border-t border-slate-200 px-4 py-3 text-xs text-slate-500">
      {appInfo ? `Keres v${appInfo.version}` : "Keres"}
    </div>
  );
}
