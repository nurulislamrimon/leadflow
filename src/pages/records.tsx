import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Download, Plus, Upload } from "lucide-react";
import { useCallback, useState } from "react";
import { useSearchParams } from "react-router";
import { Choice } from "@/components/choice";
import { Confirm } from "@/components/confirm";
import { DealBoard } from "@/components/records/deal-board";
import { type Filter, FilterBar, isFiltered } from "@/components/records/filter-bar";
import { ImportDialog } from "@/components/records/import-dialog";
import { RecordDrawer } from "@/components/records/record-drawer";
import { RecordForm } from "@/components/records/record-form";
import { RecordTable } from "@/components/records/record-table";
import { EmptyState, ErrorState, PageHeader } from "@/components/states";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { type AnyRecord, api, type BulkChange, type CsvPreview, type Entity } from "@/lib/api";
import { label } from "@/lib/format";
import { useAction, useDebounced, useShortcut, useStages } from "@/lib/hooks";
import { usePrefs } from "@/lib/prefs";
import { records } from "@/lib/records";

const PAGE_SIZE = 50;

export function RecordsPage({ entity }: { entity: Entity }) {
  const config = records[entity];
  // The open record lives in the URL, so search results and links can point at it.
  const [params, setParams] = useSearchParams();
  const openId = params.get("id");
  const creating = params.has("new");
  const open = useCallback((id: string) => setParams({ id }), [setParams]);
  const close = useCallback(() => setParams({}), [setParams]);
  useShortcut("n", useCallback(() => setParams({ new: "1" }), [setParams]));

  const [preview, setPreview] = useState<CsvPreview | null>(null);
  const pick = useAction(() => api.pickCsv(entity));
  const { dealView, setDealView } = usePrefs();
  const board = entity === "deal" && dealView === "board";

  const importCsv = () => pick.mutate(undefined, { onSuccess: setPreview });
  return (
    <>
      <PageHeader title={entity === "deal" ? "Deals & Pipeline" : label(config.plural)}>
        {entity === "deal" && (
          <div role="group" aria-label="View" className="flex rounded-md border p-0.5">
            {(["board", "table"] as const).map((view) => (
              <Button
                key={view}
                size="xs"
                variant={dealView === view ? "secondary" : "ghost"}
                aria-pressed={dealView === view}
                onClick={() => setDealView(view)}
              >
                {label(view)}
              </Button>
            ))}
          </div>
        )}
        {config.importable && (
          <Button size="sm" variant="outline" disabled={pick.isPending} onClick={importCsv}>
            <Upload /> Import
          </Button>
        )}
        <Button size="sm" title="Ctrl+N" onClick={() => setParams({ new: "1" })}>
          <Plus /> New {config.singular}
        </Button>
      </PageHeader>
      {board ? <DealBoard onOpen={open} /> : <RecordList entity={entity} onOpen={open} />}
      {openId && <RecordDrawer key={openId} entity={entity} id={openId} onClose={close} />}
      {creating && <RecordForm entity={entity} record={null} onClose={close} onSaved={open} />}
      {preview && <ImportDialog entity={entity} preview={preview} onClose={() => setPreview(null)} />}
    </>
  );
}

function RecordList({ entity, onOpen }: { entity: Entity; onOpen: (id: string) => void }) {
  const config = records[entity];
  const [filter, setFilter] = useState<Filter>({});
  const [sort, setSort] = useState<{ key: string | null; desc: boolean }>({ key: null, desc: true });
  const [page, setPage] = useState(0);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [editing, setEditing] = useState<AnyRecord | null>(null);
  const [deleting, setDeleting] = useState<string[] | null>(null);
  const hidden = usePrefs((s) => s.hidden[entity]) ?? config.columns.filter((c) => c.hiddenByDefault).map((c) => c.key);
  const setHidden = usePrefs((s) => s.setHidden);

  const search = useDebounced(filter.search ?? "");
  const query = { ...filter, search, sort: sort.key, desc: sort.desc };
  const { data, error, isPending, refetch } = useQuery({
    queryKey: ["records", entity, query, page],
    queryFn: () => api.list(entity, { ...query, limit: PAGE_SIZE, offset: page * PAGE_SIZE }),
    placeholderData: (previous) => previous,
  });
  const exportCsv = useAction(
    (ids: string[]) => api.exportCsv(entity, { ...query, ids }),
    (count) => (count === null ? null : `${count} ${config.plural} exported`),
  );
  const bulk = useAction(
    ({ ids, change }: { ids: string[]; change: BulkChange }) => api.bulk(entity, ids, change),
    (count) => `${count} ${count === 1 ? config.singular : config.plural} ${deleting ? "deleted" : "updated"}`,
  );

  const reset = () => {
    setPage(0);
    setSelected(new Set());
  };
  const ids = [...selected];
  const items = data?.items ?? [];
  const total = data?.total ?? 0;

  return (
    <>
      <FilterBar
        entity={entity}
        filter={filter}
        onChange={(next) => {
          setFilter(next);
          reset();
        }}
        hidden={hidden}
        onHiddenChange={(columns) => setHidden(entity, columns)}
      />
      {selected.size > 0 && (
        <BulkBar
          entity={entity}
          count={selected.size}
          onChange={(change) => bulk.mutate({ ids, change }, { onSuccess: () => setSelected(new Set()) })}
          onExport={() => exportCsv.mutate(ids)}
          onDelete={() => setDeleting(ids)}
          onClear={() => setSelected(new Set())}
        />
      )}
      <div className="min-h-0 flex-1 overflow-auto">
        {error ? (
          <ErrorState error={error} retry={() => void refetch()} />
        ) : isPending ? (
          <div className="space-y-2 p-5" aria-label="Loading">
            {Array.from({ length: 8 }, (_, i) => (
              <Skeleton key={i} className="h-8" />
            ))}
          </div>
        ) : items.length === 0 ? (
          isFiltered(filter) ? (
            <EmptyState title={`No matching ${config.plural}`}>Change or clear the filters to see more.</EmptyState>
          ) : (
            <EmptyState title={`No ${config.plural} yet`}>{config.empty}</EmptyState>
          )
        ) : (
          <RecordTable
            items={items}
            columns={config.columns.filter((c) => !hidden.includes(c.key))}
            sort={sort.key}
            desc={sort.desc}
            onSort={(key) => {
              setSort({ key, desc: sort.key === key && !sort.desc });
              reset();
            }}
            selected={selected}
            onSelect={setSelected}
            onOpen={(r) => onOpen(r.id)}
            onEdit={setEditing}
            onDelete={(r) => setDeleting([r.id])}
          />
        )}
      </div>
      {total > 0 && (
        <footer className="flex h-11 shrink-0 items-center gap-1 border-t px-5 text-muted-foreground">
          <span className="tabular-nums">
            {page * PAGE_SIZE + 1}-{page * PAGE_SIZE + items.length} of {total}
          </span>
          <Button size="sm" variant="ghost" className="ml-2" onClick={() => exportCsv.mutate([])}>
            <Download /> Export all
          </Button>
          <Button size="icon-sm" variant="ghost" className="ml-auto" aria-label="Previous page" disabled={page === 0} onClick={() => (setPage(page - 1), setSelected(new Set()))}>
            <ChevronLeft />
          </Button>
          <Button size="icon-sm" variant="ghost" aria-label="Next page" disabled={(page + 1) * PAGE_SIZE >= total} onClick={() => (setPage(page + 1), setSelected(new Set()))}>
            <ChevronRight />
          </Button>
        </footer>
      )}
      {editing && <RecordForm entity={entity} record={editing} onClose={() => setEditing(null)} />}
      <Confirm
        open={deleting !== null}
        title={`Delete ${deleting?.length === 1 ? `this ${config.singular}` : `${deleting?.length ?? 0} ${config.plural}`}?`}
        action="Delete"
        onClose={() => setDeleting(null)}
        onConfirm={() => deleting && bulk.mutate({ ids: deleting, change: { type: "delete" } }, { onSuccess: reset })}
      >
        Their activity and attachments are permanently deleted too. Linked records are kept.
      </Confirm>
    </>
  );
}

interface BulkProps {
  entity: Entity;
  count: number;
  onChange: (change: BulkChange) => void;
  onExport: () => void;
  onDelete: () => void;
  onClear: () => void;
}

function BulkBar({ entity, count, onChange, onExport, onDelete, onClear }: BulkProps) {
  const config = records[entity];
  const { data: stages = [] } = useStages();
  const [tag, setTag] = useState("");
  return (
    <div role="toolbar" aria-label="Selected records" className="flex shrink-0 flex-wrap items-center gap-2 border-b bg-accent px-5 py-2">
      <span className="mr-2 font-medium">{count} selected</span>
      {config.statuses && (
        <Choice label="Set status" value={null} options={config.statuses.map((s) => ({ value: s, label: label(s) }))} onChange={(value) => value && onChange({ type: "status", value })} />
      )}
      {config.priorities && (
        <Choice label="Set priority" value={null} options={config.priorities.map((p) => ({ value: p, label: label(p) }))} onChange={(value) => value && onChange({ type: "priority", value })} />
      )}
      {entity === "deal" && (
        <Choice label="Move to stage" value={null} options={stages.map((s) => ({ value: s.id, label: s.name }))} onChange={(value) => value && onChange({ type: "stage", value })} />
      )}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (tag.trim()) onChange({ type: "add_tag", value: tag });
        }}
      >
        <Input aria-label="Add tag" placeholder="Add tag, press Enter" className="h-8 w-44 bg-background" value={tag} onChange={(e) => setTag(e.target.value)} />
      </form>
      <Button size="sm" variant="ghost" onClick={onExport}>
        Export
      </Button>
      <Button size="sm" variant="ghost" className="text-destructive" onClick={onDelete}>
        Delete
      </Button>
      <Button size="sm" variant="ghost" className="ml-auto" onClick={onClear}>
        Clear selection
      </Button>
    </div>
  );
}
