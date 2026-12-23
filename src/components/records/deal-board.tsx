import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { cn } from "cn";
import { ErrorState } from "@/components/states";
import { Button } from "@/components/ui/button";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger } from "@/components/ui/context-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { api, type Stage } from "@/lib/api";
import { money } from "@/lib/format";
import { useAction, useStages } from "@/lib/hooks";
import { DueDate } from "@/lib/records";

const DRAG_TYPE = "application/x-leadflow-deal";
const STEP = 50;

export function DealBoard({ onOpen }: { onOpen: (id: string) => void }) {
  const { data: stages = [], error, refetch } = useStages();
  const move = useAction(({ id, stage }: { id: string; stage: string }) => api.bulk("deal", [id], { type: "stage", value: stage }));
  if (error) return <ErrorState error={error} retry={() => void refetch()} />;
  return (
    <div className="flex min-h-0 flex-1 gap-3 overflow-x-auto p-5">
      {stages.map((stage) => (
        <StageColumn key={stage.id} stage={stage} stages={stages} onOpen={onOpen} onMove={(id, to) => move.mutate({ id, stage: to })} />
      ))}
    </div>
  );
}

interface ColumnProps {
  stage: Stage;
  stages: Stage[];
  onOpen: (id: string) => void;
  onMove: (id: string, stage: string) => void;
}

function StageColumn({ stage, stages, onOpen, onMove }: ColumnProps) {
  const [limit, setLimit] = useState(STEP);
  const [over, setOver] = useState(false);
  const { data, isPending } = useQuery({
    queryKey: ["records", "deal", "board", stage.id, limit],
    queryFn: () => api.list("deal", { stage_id: stage.id, sort: "updated_at", desc: true, limit }),
    placeholderData: (previous) => previous,
  });
  const { data: totals = [] } = useQuery({ queryKey: ["stage-totals"], queryFn: api.stageTotals });
  const value = totals.filter((t) => t.stage_id === stage.id && t.value_minor > 0);

  return (
    <section
      aria-label={stage.name}
      className={cn("flex w-64 shrink-0 flex-col rounded-lg bg-muted", over && "ring-2 ring-ring")}
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes(DRAG_TYPE)) return;
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setOver(false)}
      onDrop={(e) => {
        setOver(false);
        const [id, from] = e.dataTransfer.getData(DRAG_TYPE).split("|");
        if (id && from !== stage.id) onMove(id, stage.id);
      }}
    >
      <header className="px-3 pt-2.5 pb-2">
        <h2 className="flex justify-between font-medium">
          <span className="truncate">{stage.name}</span>
          <span className="text-muted-foreground tabular-nums">{data?.total ?? ""}</span>
        </h2>
        <p className="h-4 truncate text-xs text-muted-foreground tabular-nums">
          {value.map((t) => money(t.value_minor, t.currency, true)).join(" + ")}
        </p>
      </header>
      <div className="flex-1 space-y-2 overflow-y-auto px-2 pb-2">
        {isPending && <Skeleton className="h-16" />}
        {data?.items.map((deal) => (
          <ContextMenu key={deal.id}>
            <ContextMenuTrigger asChild>
              <button
                type="button"
                draggable
                onDragStart={(e) => {
                  e.dataTransfer.setData(DRAG_TYPE, `${deal.id}|${stage.id}`);
                  e.dataTransfer.effectAllowed = "move";
                }}
                onClick={() => onOpen(deal.id)}
                className="block w-full rounded-md border bg-card p-2.5 text-left outline-none hover:border-ring focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span className="block font-medium break-words">{deal.name}</span>
                {deal.company_name && <span className="block truncate text-muted-foreground">{deal.company_name}</span>}
                <span className="mt-1.5 flex justify-between gap-2 text-xs">
                  <span className="tabular-nums">{money(deal.value_minor, deal.currency)}</span>
                  {stage.kind === "open" && <DueDate value={deal.expected_close_date} />}
                </span>
              </button>
            </ContextMenuTrigger>
            <ContextMenuContent>
              {stages
                .filter((s) => s.id !== stage.id)
                .map((s) => (
                  <ContextMenuItem key={s.id} onSelect={() => onMove(deal.id, s.id)}>
                    Move to {s.name}
                  </ContextMenuItem>
                ))}
            </ContextMenuContent>
          </ContextMenu>
        ))}
        {data && data.total > data.items.length && (
          <Button variant="ghost" size="sm" className="w-full" onClick={() => setLimit(limit + STEP)}>
            Show more
          </Button>
        )}
      </div>
    </section>
  );
}
