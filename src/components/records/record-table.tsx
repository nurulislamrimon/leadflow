import { ArrowDown, ArrowUp } from "lucide-react";
import { Checkbox } from "@/components/ui/checkbox";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from "@/components/ui/context-menu";
import type { AnyRecord } from "@/lib/api";
import type { Column } from "@/lib/records";

interface Props {
  items: AnyRecord[];
  columns: Column[];
  sort: string | null;
  desc: boolean;
  onSort: (key: string) => void;
  selected: Set<string>;
  onSelect: (selected: Set<string>) => void;
  onOpen: (record: AnyRecord) => void;
  onEdit: (record: AnyRecord) => void;
  onDelete: (record: AnyRecord) => void;
}

export function RecordTable({ items, columns, sort, desc, onSort, selected, onSelect, onOpen, onEdit, onDelete }: Props) {
  const all = items.length > 0 && items.every((r) => selected.has(r.id));
  const some = items.some((r) => selected.has(r.id));
  const toggle = (id: string, on: boolean) => {
    const next = new Set(selected);
    if (on) next.add(id);
    else next.delete(id);
    onSelect(next);
  };
  const heading = (key: string, text: string, sortable = true, align?: "right") => (
    <th
      key={key}
      scope="col"
      aria-sort={sort === key ? (desc ? "descending" : "ascending") : undefined}
      className={`h-9 px-3 font-medium whitespace-nowrap ${align === "right" ? "text-right" : ""}`}
    >
      {sortable ? (
        <button type="button" className="inline-flex items-center gap-1 hover:text-foreground" onClick={() => onSort(key)}>
          {text}
          {sort === key && (desc ? <ArrowDown className="size-3" /> : <ArrowUp className="size-3" />)}
        </button>
      ) : (
        text
      )}
    </th>
  );

  return (
    <table className="w-full text-left">
      <thead className="sticky top-0 z-10 bg-background text-xs text-muted-foreground shadow-[inset_0_-1px_0_var(--border)]">
        <tr>
          <th className="w-10 pl-5">
            <Checkbox
              aria-label="Select all on this page"
              checked={all ? true : some ? "indeterminate" : false}
              onCheckedChange={(on) => onSelect(new Set(on === true ? items.map((r) => r.id) : []))}
            />
          </th>
          {heading("name", "Name")}
          {columns.map((c) => heading(c.key, c.label, c.sortable, c.align))}
        </tr>
      </thead>
      <tbody>
        {items.map((record) => (
          <ContextMenu key={record.id}>
            <ContextMenuTrigger asChild>
              <tr
                data-state={selected.has(record.id) ? "selected" : undefined}
                className="border-b hover:bg-muted data-[state=selected]:bg-accent"
                onClick={() => onOpen(record)}
              >
                <td className="w-10 pl-5" onClick={(e) => e.stopPropagation()}>
                  <Checkbox
                    aria-label={`Select ${record.name}`}
                    checked={selected.has(record.id)}
                    onCheckedChange={(on) => toggle(record.id, on === true)}
                  />
                </td>
                <td className="h-10 max-w-72 truncate px-3 font-medium">
                  <button
                    type="button"
                    className="max-w-full truncate hover:underline"
                    onClick={(e) => {
                      e.stopPropagation();
                      onOpen(record);
                    }}
                  >
                    {record.name}
                  </button>
                </td>
                {columns.map((c) => (
                  <td key={c.key} className={`max-w-60 truncate px-3 ${c.align === "right" ? "text-right tabular-nums" : ""}`}>
                    {c.cell(record as never)}
                  </td>
                ))}
              </tr>
            </ContextMenuTrigger>
            <ContextMenuContent>
              <ContextMenuItem onSelect={() => onOpen(record)}>Open</ContextMenuItem>
              <ContextMenuItem onSelect={() => onEdit(record)}>Edit</ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem variant="destructive" onSelect={() => onDelete(record)}>
                Delete
              </ContextMenuItem>
            </ContextMenuContent>
          </ContextMenu>
        ))}
      </tbody>
    </table>
  );
}
