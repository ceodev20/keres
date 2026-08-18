import { useEffect } from "react";

import { useAppStore } from "../stores/appStore";

export function useAppBootstrap(): void {
  const load = useAppStore((state) => state.load);
  const appInfo = useAppStore((state) => state.appInfo);

  useEffect(() => {
    if (appInfo === null) {
      void load();
    }
  }, [appInfo, load]);
}
