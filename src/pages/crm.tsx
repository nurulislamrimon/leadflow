import { useQuery } from "@tanstack/react-query";
import { ActivityList } from "@/components/records/timeline";
import { EmptyState, ErrorState, PageHeader } from "@/components/states";
import { api } from "@/lib/api";

/** Work across all records: what is due, and what happened. */
export function CrmPage() {
  const tasks = useQuery({ queryKey: ["tasks"], queryFn: api.openTasks });
  const recent = useQuery({ queryKey: ["recent"], queryFn: api.recentActivity });
  const columns = [
    { title: "Open tasks", query: tasks, empty: "No open tasks", hint: "Add a task from any record's Activity section." },
    { title: "All activity", query: recent, empty: "No activity yet", hint: "Notes, calls, emails and meetings you log appear here." },
  ];
  return (
    <>
      <PageHeader title="CRM" />
      <div className="grid min-h-0 flex-1 grid-cols-2 divide-x">
        {columns.map(({ title, query, empty, hint }) => (
          <section key={title} className="min-h-0 overflow-y-auto px-5 py-4">
            <h2 className="border-b pb-2 font-semibold">{title}</h2>
            {query.error ? (
              <ErrorState error={query.error} retry={() => void query.refetch()} />
            ) : query.data?.length === 0 ? (
              <EmptyState title={empty}>{hint}</EmptyState>
            ) : (
              <ActivityList items={query.data ?? []} showRecord />
            )}
          </section>
        ))}
      </div>
    </>
  );
}
