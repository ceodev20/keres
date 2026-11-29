import { createContext, useContext } from "react";
import type { SessionResponse } from "./types";

export interface SessionContextValue {
  session: SessionResponse;
  refresh: () => Promise<void>;
  clear: () => void;
}

export const SessionContext = createContext<SessionContextValue | null>(null);

export function useSession(): SessionContextValue {
  const value = useContext(SessionContext);
  if (!value) throw new Error("Session context is unavailable");
  return value;
}
