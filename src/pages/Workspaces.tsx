import { WorkspaceCard } from "../components/WorkspaceCard";
import { SectionHeader } from "../components/ui";

export function Workspaces() {
  return (
    <div className="mx-auto max-w-4xl space-y-6">
      <SectionHeader
        title="Workspaces"
        description="Separate client environments. Each workspace keeps its own Cloud runner, profiles, tasks, schedules, credits budget, and client access."
      />
      <WorkspaceCard />
    </div>
  );
}
