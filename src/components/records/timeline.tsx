import { Trash2 } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { Choice } from "@/components/choice";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { type Activity, type ActivityKind, api, type Entity } from "@/lib/api";
import { dateTime, label } from "@/lib/format";
import { useAction } from "@/lib/hooks";
import { recordPath } from "@/lib/nav";
import { DueDate } from "@/lib/records";

const kinds: ActivityKind[] = ["note", "call", "email", "meeting", "task"];

export function ActivityComposer({ entity, id }: { entity: Entity; id: string }) {
  const [kind, setKind] = useState<ActivityKind>("note");
  const [body, setBody] = useState("");
  const [due, setDue] = useState("");
  const add = useAction(api.addActivity);
  return (
    <form
      className="space-y-2"
      onSubmit={(event) => {
        event.preventDefault();
        add.mutate(
          { entity, record_id: id, kind, body, due_at: kind === "task" ? due || null : null },
          { onSuccess: () => (setBody(""), setDue("")) },
        );
      }}
    >
      <Textarea
        aria-label="Details"
        rows={2}
        placeholder={kind === "task" ? "What needs to be done?" : "What happened?"}
        value={body}
        onChange={(e) => setBody(e.target.value)}
      />
      <div className="flex items-center gap-2">
        <Choice
          label="Activity type"
          value={kind}
          options={kinds.map((k) => ({ value: k, label: label(k) }))}
          onChange={(k) => k && setKind(k as ActivityKind)}
        />
        {kind === "task" && (
          <Input type="date" aria-label="Due date" className="h-8 w-36" value={due} onChange={(e) => setDue(e.target.value)} />
        )}
        <Button type="submit" size="sm" className="ml-auto" disabled={!body.trim() || add.isPending}>
          Add {kind}
        </Button>
      </div>
    </form>
  );
}

export function ActivityList({ items, showRecord = false }: { items: Activity[]; showRecord?: boolean }) {
  const done = useAction(({ id, value }: { id: string; value: boolean }) => api.setTaskDone(id, value));
  const remove = useAction(api.deleteActivity, "Activity deleted");
  return (
    <ul className="divide-y">
      {items.map((a) => (
        <li key={a.id} className="group flex items-start gap-2.5 py-2.5">
          {a.kind === "task" && (
            <Checkbox
              className="mt-0.5"
              aria-label={`Done: ${a.body}`}
              checked={a.completed_at !== null}
              onCheckedChange={(value) => done.mutate({ id: a.id, value: value === true })}
            />
          )}
          <div className="min-w-0 flex-1">
            <p className={`selectable break-words whitespace-pre-wrap ${a.completed_at ? "text-muted-foreground line-through" : ""}`}>
              {a.body}
            </p>
            <p className="flex flex-wrap gap-x-2 text-xs text-muted-foreground">
              <span>{a.kind === "system" ? "Update" : label(a.kind)}</span>
              {showRecord && (
                <Link className="text-foreground hover:underline" to={recordPath(a.entity, a.record_id)}>
                  {a.record_name}
                </Link>
              )}
              {a.kind === "task" && a.due_at && !a.completed_at ? (
                <span>
                  Due <DueDate value={a.due_at} />
                </span>
              ) : (
                <time dateTime={a.created_at}>{dateTime(a.created_at)}</time>
              )}
            </p>
          </div>
          {a.kind !== "system" && (
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Delete activity"
              className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
              onClick={() => remove.mutate(a.id)}
            >
              <Trash2 />
            </Button>
          )}
        </li>
      ))}
    </ul>
  );
}
