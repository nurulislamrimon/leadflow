import { useQuery } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useState } from "react";
import { useNavigate } from "react-router";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { api, type Entity } from "@/lib/api";
import { label } from "@/lib/format";
import { useDebounced } from "@/lib/hooks";
import { bottomNav, entityPath, mainNav, recordPath } from "@/lib/nav";
import { records } from "@/lib/records";

export function CommandMenu({ onClose }: { onClose: () => void }) {
  const navigate = useNavigate();
  const [term, setTerm] = useState("");
  const search = useDebounced(term.trim());
  const { data: hits = [], isFetching } = useQuery({
    queryKey: ["search", search],
    queryFn: () => api.search(search),
    enabled: search !== "",
  });
  const go = (path: string) => {
    onClose();
    void navigate(path);
  };
  const matches = (text: string) => text.toLowerCase().includes(term.trim().toLowerCase());
  const create = (Object.keys(records) as Entity[]).filter((e) => matches(`New ${records[e].singular}`));
  const pages = [...mainNav, ...bottomNav].filter((n) => matches(n.label));

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="top-[20%] translate-y-0 overflow-hidden p-0" showCloseButton={false}>
        <DialogTitle className="sr-only">Search and commands</DialogTitle>
        <DialogDescription className="sr-only">Find a record, open a page or create something</DialogDescription>
        <Command shouldFilter={false}>
          <CommandInput placeholder="Search records or type a command" value={term} onValueChange={setTerm} />
          <CommandList>
            <CommandEmpty>{isFetching ? "Searching" : "Nothing found"}</CommandEmpty>
            {search !== "" && hits.length > 0 && (
              <CommandGroup heading="Records">
                {hits.map((h) => (
                  <CommandItem key={h.id} value={h.id} onSelect={() => go(recordPath(h.entity, h.id))}>
                    <span className="truncate">{h.name}</span>
                    <span className="ml-auto text-xs text-muted-foreground">{label(h.entity)}</span>
                  </CommandItem>
                ))}
              </CommandGroup>
            )}
            {create.length > 0 && (
              <CommandGroup heading="Create">
                {create.map((e) => (
                  <CommandItem key={e} value={`new-${e}`} onSelect={() => go(`${entityPath[e]}?new=1`)}>
                    <Plus /> New {records[e].singular}
                  </CommandItem>
                ))}
              </CommandGroup>
            )}
            {pages.length > 0 && (
              <CommandGroup heading="Go to">
                {pages.map((n) => (
                  <CommandItem key={n.path} value={n.path} onSelect={() => go(n.path)}>
                    <n.icon /> {n.label}
                  </CommandItem>
                ))}
              </CommandGroup>
            )}
          </CommandList>
        </Command>
      </DialogContent>
    </Dialog>
  );
}
