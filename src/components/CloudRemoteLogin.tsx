import { useEffect } from "react";
import { Monitor, X } from "lucide-react";

import type { CloudRemoteLogin } from "../types";
import { closeCloudRemoteLogin } from "../services/cloud";
import { Button } from "./ui";

export function CloudRemoteLoginModal({
  login,
  onClose,
}: {
  login: CloudRemoteLogin;
  onClose: () => void;
}) {
  useEffect(() => {
    return () => {
      void closeCloudRemoteLogin(login.sessionId).catch(() => undefined);
    };
  }, [login.sessionId]);

  return (
    <div className="fixed inset-0 z-[100] flex h-screen w-screen flex-col bg-black">
      <div className="flex items-center justify-between border-b border-line bg-surface px-4 py-3">
        <div className="flex items-center gap-2 text-sm font-medium text-text">
          <Monitor className="h-4 w-4" /> Cloud browser
        </div>
        <Button variant="ghost" size="sm" onClick={onClose} aria-label="Close cloud browser">
          <X className="h-4 w-4" />
        </Button>
      </div>
      <iframe
        title="Keres cloud browser"
        src={login.viewUrl}
        className="min-h-0 w-full flex-1 border-0 bg-black"
        allow="clipboard-read; clipboard-write"
      />
    </div>
  );
}
