import { useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { Link } from "react-router";
import { ActivityList } from "@/components/records/timeline";
import { EmptyState, ErrorState, PageHeader } from "@/components/states";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { api } from "@/lib/api";
import { money } from "@/lib/format";
import { recordPath } from "@/lib/nav";
import { DueDate } from "@/lib/records";

function Stat({ label, value, note, to }: { label: string; value: ReactNode; note?: string; to: string }) {
  return (
    <Link to={to} className="block min-w-0 px-5 py-4 outline-none hover:bg-muted focus-visible:bg-muted">
      <p className="text-muted-foreground">{label}</p>
      <p className="mt-0.5 truncate text-xl font-semibold tracking-tight tabular-nums">{value}</p>
      <p className="h-4 truncate text-xs text-muted-foreground">{note}</p>
    </Link>
  );
}

function Panel({ title, empty, children }: { title: string; empty: string | false; children: ReactNode }) {
  return (
    <section>
      <h2 className="border-b pb-2 font-semibold">{title}</h2>
      {empty ? <p className="py-3 text-muted-foreground">{empty}</p> : children}
    </section>
  );
}

export function OverviewPage() {
  const { data, error, refetch } = useQuery({ queryKey: ["overview"], queryFn: api.overview });
  return (
    <>
      <PageHeader title="Overview" />
      <div className="min-h-0 flex-1 overflow-y-auto">
        {error ? <ErrorState error={error} retry={() => void refetch()} /> : data ? <Content data={data} /> : <Skeleton className="m-5 h-40" />}
      </div>
    </>
  );
}

function Content({ data: { counts, pipeline, follow_ups, tasks, recent } }: { data: Awaited<ReturnType<typeof api.overview>> }) {
  const closed = counts.won_deals + counts.lost_deals;
  if (counts.companies + counts.contacts + counts.leads + counts.open_deals + closed === 0) {
    return (
      <EmptyState
        title="Your workspace is empty"
        action={
          <>
            <Button size="sm" asChild>
              <Link to="/companies?new=1">Add a company</Link>
            </Button>
            <Button size="sm" variant="outline" asChild>
              <Link to="/contacts">Import contacts</Link>
            </Button>
          </>
        }
      >
        Add a company or import contacts. Your pipeline, follow-ups and activity will appear here.
      </EmptyState>
    );
  }
  return (
    <>
      <div className="grid grid-cols-3 divide-x border-b xl:grid-cols-6">
        <Stat to="/leads" label="Leads" value={counts.leads} note={`${counts.qualified_leads} qualified`} />
        <Stat to="/companies" label="Companies" value={counts.companies} />
        <Stat to="/contacts" label="Contacts" value={counts.contacts} />
        <Stat to="/deals" label="Active deals" value={counts.open_deals} />
        <Stat
          to="/deals"
          label="Pipeline value"
          value={pipeline[0] ? money(pipeline[0].value_minor, pipeline[0].currency, true) : "None"}
          note={pipeline.slice(1).map((p) => `+ ${money(p.value_minor, p.currency, true)}`).join(" ")}
        />
        <Stat
          to="/deals"
          label="Win rate"
          value={closed ? `${Math.round((counts.won_deals / closed) * 100)}%` : "None"}
          note={closed ? `${counts.won_deals} won of ${closed} closed` : "No closed deals"}
        />
      </div>
      <div className="grid gap-x-10 gap-y-6 p-5 lg:grid-cols-2">
        <div className="space-y-6">
          <Panel title="Follow-ups" empty={follow_ups.length === 0 && "No follow-ups scheduled."}>
            <ul className="divide-y">
              {follow_ups.map((f) => (
                <li key={f.id} className="flex justify-between gap-3 py-2.5">
                  <Link className="truncate hover:underline" to={recordPath("lead", f.id)}>
                    {f.name}
                  </Link>
                  <DueDate value={f.next_follow_up_at} />
                </li>
              ))}
            </ul>
          </Panel>
          <Panel title="Tasks" empty={tasks.length === 0 && "No open tasks."}>
            <ActivityList items={tasks} showRecord />
          </Panel>
        </div>
        <Panel title="Recent activity" empty={recent.length === 0 && "Notes, calls and deal changes appear here."}>
          <ActivityList items={recent} showRecord />
        </Panel>
      </div>
    </>
  );
}
