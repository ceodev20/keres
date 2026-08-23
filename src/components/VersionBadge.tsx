import { useAppStore } from "../stores/appStore";

export function VersionBadge() {
  const appInfo = useAppStore((state) => state.appInfo);

  return (
    <div className="border-t border-line px-4 py-3 text-xs text-muted">
      {appInfo ? `Keres v${appInfo.version}` : "Keres"}
    </div>
  );
}
