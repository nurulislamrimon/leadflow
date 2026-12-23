import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, Paperclip, Pencil, Trash2 } from "lucide-react";
import { type ReactNode, useState } from "react";
import { Link } from "react-router";
import { toast } from "sonner";
import { Confirm } from "@/components/confirm";
import { RecordForm } from "@/components/records/record-form";
import { ActivityComposer, ActivityList } from "@/components/records/timeline";
import { ErrorState } from "@/components/states";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { type AnyRecord, api, type Attachment, type Entity, type Named } from "@/lib/api";
import { date, fileSize, label, money } from "@/lib/format";
import { useAction, useLookups } from "@/lib/hooks";
import { recordPath } from "@/lib/nav";
import { type FormField, records } from "@/lib/records";

const open = (url: string) => openUrl(url).catch(() => toast.error("The link could not be opened."));

function ExternalLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <button type="button" className="selectable break-all text-left text-primary hover:underline" onClick={() => open(href)}>
      {children}
    </button>
  );
}

function fieldValue(field: FormField, record: AnyRecord): ReactNode {
  const raw = record as unknown as Record<string, unknown>;
  switch (field.type) {
    case "company":
    case "contact": {
      const id = raw[`${field.key}_id`];
      return id ? (
        <Link className="text-primary hover:underline" to={recordPath(field.type, String(id))}>
          {String(raw[`${field.key}_name`])}
        </Link>
      ) : null;
    }
    case "contacts": {
      const people = raw.contacts as Named[];
      return people.length === 0
        ? null
        : people.map((p) => (
            <Link key={p.id} className="mr-3 text-primary hover:underline" to={recordPath("contact", p.id)}>
              {p.name}
            </Link>
          ));
    }
    case "money":
      return "value_minor" in record ? money(record.value_minor, record.currency) : null;
    case "stage":
      return "stage_name" in record ? record.stage_name : null;
    default: {
      const value = raw[field.key];
      if (value === null || value === undefined || value === "") return null;
      const text = String(value);
      if (field.type === "email") return <ExternalLink href={`mailto:${text}`}>{text}</ExternalLink>;
      if (field.type === "url") return <ExternalLink href={text}>{text.replace(/^https?:\/\/|\/$/g, "")}</ExternalLink>;
      if (field.type === "date") return date(text);
      return field.type === "select" ? label(text) : text;
    }
  }
}

function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="space-y-2 border-t px-5 py-4">
      <div className="flex min-h-6 items-center justify-between">
        <h3 className="font-semibold">{title}</h3>
        {action}
      </div>
      {children}
    </section>
  );
}

function Attachments({ entity, id }: { entity: Entity; id: string }) {
  const { data = [] } = useQuery({ queryKey: ["attachments", entity, id], queryFn: () => api.attachments(entity, id) });
  const add = useAction(() => api.addAttachment(entity, id), (added) => (added ? "File attached" : null));
  const save = useAction(api.saveAttachmentAs, (saved) => (saved ? "File saved" : null));
  const remove = useAction(api.deleteAttachment, "Attachment deleted");
  const [deleting, setDeleting] = useState<Attachment | null>(null);
  return (
    <Section
      title="Attachments"
      action={
        <Button variant="ghost" size="xs" disabled={add.isPending} onClick={() => add.mutate(undefined)}>
          <Paperclip /> Attach file
        </Button>
      }
    >
      {data.length === 0 && <p className="text-muted-foreground">No files attached.</p>}
      <ul>
        {data.map((a) => (
          <li key={a.id} className="flex items-center gap-2 py-1">
            <span className="min-w-0 flex-1 truncate">{a.file_name}</span>
            <span className="text-xs text-muted-foreground">{fileSize(a.size_bytes)}</span>
            <Button variant="ghost" size="icon-xs" aria-label={`Save a copy of ${a.file_name}`} onClick={() => save.mutate(a.id)}>
              <Download />
            </Button>
            <Button variant="ghost" size="icon-xs" aria-label={`Delete ${a.file_name}`} onClick={() => setDeleting(a)}>
              <Trash2 />
            </Button>
          </li>
        ))}
      </ul>
      <Confirm
        open={deleting !== null}
        title="Delete this attachment?"
        action="Delete"
        onClose={() => setDeleting(null)}
        onConfirm={() => deleting && remove.mutate(deleting.id)}
      >
        {deleting?.file_name} will be removed from LeadFlow. Your original file is not touched.
      </Confirm>
    </Section>
  );
}

export function RecordDrawer({ entity, id, onClose }: { entity: Entity; id: string; onClose: () => void }) {
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const { data: record, error, refetch } = useQuery({ queryKey: ["record", entity, id], queryFn: () => api.get(entity, id) });
  const { data: custom } = useQuery({ queryKey: ["custom", id], queryFn: () => api.customValues(id) });
  const { data: timeline = [] } = useQuery({ queryKey: ["timeline", entity, id], queryFn: () => api.timeline(entity, id) });
  const { data: lookups } = useLookups();
  const { singular, form } = records[entity];
  const remove = useAction(() => api.bulk(entity, [id], { type: "delete" }), `${label(singular)} deleted`);
  const customFields = lookups?.custom_fields.filter((f) => f.entity === entity && custom?.[f.id]) ?? [];

  return (
    <Sheet open onOpenChange={(next) => !next && onClose()}>
      <SheetContent className="w-[30rem] gap-0 overflow-y-auto sm:max-w-none">
        <SheetHeader className="px-5 pr-12">
          <SheetTitle className="selectable text-base break-words">{record?.name ?? label(singular)}</SheetTitle>
          <SheetDescription>{record ? `${label(singular)}, added ${date(record.created_at)}` : "Loading"}</SheetDescription>
        </SheetHeader>
        {error ? (
          <ErrorState error={error} retry={() => void refetch()} />
        ) : !record ? (
          <Skeleton className="m-5 h-48" />
        ) : (
          <>
            <div className="flex gap-2 px-5 pb-4">
              <Button size="sm" variant="outline" onClick={() => setEditing(true)}>
                <Pencil /> Edit
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setDeleting(true)}>
                <Trash2 /> Delete
              </Button>
            </div>
            <dl className="grid grid-cols-[8.5rem_1fr] gap-x-3 gap-y-2 px-5 pb-4">
              {form
                .filter((f) => f.key !== "name" && f.key !== "currency")
                .map((f) => {
                  const value = fieldValue(f, record);
                  return (
                    value !== null && (
                      <div key={f.key} className="contents">
                        <dt className="text-muted-foreground">{f.label}</dt>
                        <dd className="selectable min-w-0 break-words whitespace-pre-wrap">{value}</dd>
                      </div>
                    )
                  );
                })}
              {customFields.map((f) => {
                const value = custom?.[f.id] ?? "";
                return (
                  <div key={f.id} className="contents">
                    <dt className="text-muted-foreground">{f.name}</dt>
                    <dd className="selectable min-w-0 break-words">
                      {f.kind === "url" ? <ExternalLink href={value}>{value}</ExternalLink> : f.kind === "date" ? date(value) : value}
                    </dd>
                  </div>
                );
              })}
              {record.tags.length > 0 && (
                <div className="contents">
                  <dt className="text-muted-foreground">Tags</dt>
                  <dd className="flex flex-wrap gap-1">
                    {record.tags.map((t) => (
                      <Badge key={t} variant="secondary">
                        {t}
                      </Badge>
                    ))}
                  </dd>
                </div>
              )}
            </dl>
            <Attachments entity={entity} id={id} />
            <Section title="Activity">
              <ActivityComposer entity={entity} id={id} />
              <ActivityList items={timeline} />
            </Section>
          </>
        )}
        {editing && record && <RecordForm entity={entity} record={record} onClose={() => setEditing(false)} />}
        <Confirm
          open={deleting}
          title={`Delete this ${singular}?`}
          action="Delete"
          onClose={() => setDeleting(false)}
          onConfirm={() => remove.mutate(undefined, { onSuccess: onClose })}
        >
          {record?.name} and its activity and attachments will be permanently deleted. Linked records are kept.
        </Confirm>
      </SheetContent>
    </Sheet>
  );
}
