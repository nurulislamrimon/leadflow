import { useQuery } from "@tanstack/react-query";
import { Bookmark, Columns3, Search, Trash2 } from "lucide-react";
import { useState } from "react";
import { Choice } from "@/components/choice";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { api, type Entity, type ListQuery } from "@/lib/api";
import { label } from "@/lib/format";
import { useAction, useLookups, useStages } from "@/lib/hooks";
import { records } from "@/lib/records";

export type Filter = Pick<ListQuery, "search" | "status" | "priority" | "stage_id" | "source_id" | "tag_id" | "duplicates">;
export const isFiltered = (f: Filter) => Object.values(f).some(Boolean);

interface Props {
  entity: Entity;
  filter: Filter;
  onChange: (filter: Filter) => void;
  hidden: string[];
  onHiddenChange: (hidden: string[]) => void;
}

export function FilterBar({ entity, filter, onChange, hidden, onHiddenChange }: Props) {
  const config = records[entity];
  const { data: lookups } = useLookups();
  const { data: stages = [] } = useStages();
  const named = (items: { id: string; name: string }[] = []) => items.map((i) => ({ value: i.id, label: i.name }));
  const plain = (items: string[]) => items.map((i) => ({ value: i, label: label(i) }));

  return (
    <div className="flex shrink-0 flex-wrap items-center gap-2 border-b px-5 py-2">
      <div className="relative">
        <Search aria-hidden className="absolute top-2 left-2.5 size-4 text-muted-foreground" />
        <Input
          type="search"
          aria-label={`Search ${config.plural}`}
          placeholder={`Search ${config.plural}`}
          className="h-8 w-56 pl-8"
          value={filter.search ?? ""}
          onChange={(e) => onChange({ ...filter, search: e.target.value })}
        />
      </div>
      {config.statuses && (
        <Choice label="Status" none="Any status" value={filter.status ?? null} options={plain(config.statuses)} onChange={(status) => onChange({ ...filter, status })} />
      )}
      {config.priorities && (
        <Choice label="Priority" none="Any priority" value={filter.priority ?? null} options={plain(config.priorities)} onChange={(priority) => onChange({ ...filter, priority })} />
      )}
      {entity === "deal" && (
        <Choice label="Stage" none="Any stage" value={filter.stage_id ?? null} options={named(stages)} onChange={(stage_id) => onChange({ ...filter, stage_id })} />
      )}
      {(entity === "contact" || entity === "lead") && (
        <Choice label="Source" none="Any source" value={filter.source_id ?? null} options={named(lookups?.sources)} onChange={(source_id) => onChange({ ...filter, source_id })} />
      )}
      <Choice label="Tag" none="Any tag" value={filter.tag_id ?? null} options={named(lookups?.tags)} onChange={(tag_id) => onChange({ ...filter, tag_id })} />
      <Button
        size="sm"
        variant={filter.duplicates ? "secondary" : "ghost"}
        aria-pressed={Boolean(filter.duplicates)}
        onClick={() => onChange({ ...filter, duplicates: !filter.duplicates })}
      >
        Duplicates
      </Button>
      {isFiltered(filter) && (
        <Button size="sm" variant="ghost" onClick={() => onChange({})}>
          Clear
        </Button>
      )}
      <div className="ml-auto flex gap-1">
        <Segments entity={entity} filter={filter} onApply={onChange} />
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button size="sm" variant="ghost">
              <Columns3 /> Columns
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {config.columns.map((c) => (
              <DropdownMenuCheckboxItem
                key={c.key}
                checked={!hidden.includes(c.key)}
                onSelect={(e) => e.preventDefault()}
                onCheckedChange={(on) => onHiddenChange(on ? hidden.filter((h) => h !== c.key) : [...hidden, c.key])}
              >
                {c.label}
              </DropdownMenuCheckboxItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </div>
  );
}

function Segments({ entity, filter, onApply }: { entity: Entity; filter: Filter; onApply: (filter: Filter) => void }) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const { data = [] } = useQuery({ queryKey: ["segments", entity], queryFn: () => api.segments(entity) });
  const save = useAction((segment: string) => api.saveSegment(entity, segment, JSON.stringify(filter)), "Segment saved");
  const remove = useAction(api.deleteSegment);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost">
          <Bookmark /> Segments
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-72 space-y-2 p-3">
        {data.length === 0 && <p className="text-muted-foreground">Set filters, then save them here to reuse them.</p>}
        {data.map((s) => (
          <div key={s.id} className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="sm"
              className="min-w-0 flex-1 justify-start font-normal"
              onClick={() => {
                onApply(JSON.parse(s.filter) as Filter);
                setOpen(false);
              }}
            >
              <span className="truncate">{s.name}</span>
            </Button>
            <Button variant="ghost" size="icon-xs" aria-label={`Delete segment ${s.name}`} onClick={() => remove.mutate(s.id)}>
              <Trash2 />
            </Button>
          </div>
        ))}
        {isFiltered(filter) && (
          <form
            className="flex gap-2 border-t pt-2"
            onSubmit={(e) => {
              e.preventDefault();
              save.mutate(name, { onSuccess: () => setName("") });
            }}
          >
            <Input aria-label="Segment name" placeholder="Name this filter" className="h-8" value={name} onChange={(e) => setName(e.target.value)} />
            <Button size="sm" type="submit" disabled={!name.trim()}>
              Save
            </Button>
          </form>
        )}
      </PopoverContent>
    </Popover>
  );
}
