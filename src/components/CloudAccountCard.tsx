import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { Cloud } from "lucide-react";

import { getCloudStatus } from "../services/cloud";
import { toKeresError } from "../lib/errors";
import { useAuthStore } from "../stores/authStore";
import { Badge, Button, Card, CardBody, CardHeader } from "./ui";
import { RemoteAccessCard } from "./RemoteAccessCard";
import type { CloudStatus } from "../types";

export function CloudAccountCard() {
  const status = useAuthStore((store) => store.status);
  const entitlement = useAuthStore((store) => store.entitlement);
  const checkout = useAuthStore((store) => store.checkout);
  const [cloud, setCloud] = useState<CloudStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!status?.signedIn || !entitlement?.cloudEnabled) {
      setCloud(null);
      return;
    }
    let cancelled = false;
    void getCloudStatus()
      .then((next) => {
        if (!cancelled) setCloud(next);
      })
      .catch((cause) => {
        if (!cancelled) setError(toKeresError(cause).message);
      });
    return () => {
      cancelled = true;
    };
  }, [status?.signedIn, entitlement?.cloudEnabled]);

  const machine = cloud?.machines[0] ?? null;

  return (
    <Card data-testid="cloud-account-card">
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <Cloud size={14} className="text-brand-500" aria-hidden="true" />
            Keres Cloud
          </span>
        }
        description="Scheduled browser automation that sleeps between runs."
        actions={
          entitlement?.cloudEnabled ? (
            <Badge tone={machine ? "success" : "neutral"}>
              {machine ? "Set up" : "Included with Plus/Pro"}
            </Badge>
          ) : undefined
        }
      />
      <CardBody className="space-y-3">
        {!status?.signedIn ? (
          <p className="text-sm text-muted">
            Sign in above to manage cloud execution. Local browsing, agents, and tasks stay
            available without an account.
          </p>
        ) : entitlement?.cloudEnabled ? (
          machine ? (
            <div className="flex flex-wrap items-center justify-between gap-3 text-sm">
              <div>
                <p className="font-medium text-text">
                  {machine.state === "running" ? "Running in the cloud" : "Ready to run"}
                </p>
                <p className="text-xs text-muted">
                  {cloud?.usageMinutes ?? 0} minutes used this month - {machine.region} -{" "}
                  {machine.size}
                </p>
              </div>
              <Link to="/cloud">
                <Button size="sm" variant="secondary">
                  Open Cloud
                </Button>
              </Link>
            </div>
          ) : (
            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="text-sm text-muted">
                Cloud execution is included with Plus and Pro. Enable it and choose a profile to run
                scheduled tasks without keeping this device awake.
              </p>
              <Link to="/cloud">
                <Button size="sm">Set up Cloud</Button>
              </Link>
            </div>
          )
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-sm text-muted">
              Cloud execution is part of Keres Plus and Pro. Keep schedules running while this device is
              asleep, with usage tracked in this account.
            </p>
            <div className="flex gap-2">
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  void checkout();
                }}
              >
                See plans
              </Button>
              <Link to="/cloud">
                <Button size="sm" variant="ghost">
                  Learn more
                </Button>
              </Link>
            </div>
          </div>
        )}
        {status?.signedIn ? <RemoteAccessCard /> : null}
        {error ? <p className="text-xs text-danger">{error}</p> : null}
      </CardBody>
    </Card>
  );
}
