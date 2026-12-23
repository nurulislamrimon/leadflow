import { useQuery } from "@tanstack/react-query";
import { ChevronsUpDown, X } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { api, type Entity, type Named } from "@/lib/api";
import { useDebounced } from "@/lib/hooks";

interface Props {
  entity: Entity;
  value: Named[];
  onChange: (value: Named[]) => void;
  multiple?: boolean;
  label: string;
  id?: string;
}

/** Searches records on demand, so it works however many there are. */
export function RecordPicker({ entity, value, onChange, multiple = false, label, id }: Props) {
  const [open, setOpen] = useState(false);
  const [term, setTerm] = useState("");
  const search = useDebounced(term);
  const { data, isFetching } = useQuery({
    queryKey: ["records", entity, "picker", search],
    queryFn: () => api.list(entity, { search, sort: "name", limit: 20 }),
    enabled: open,
  });
  const options = (data?.items ?? []).filter((o) => !value.some((v) => v.id === o.id));

  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {value.map((v) => (
        <span key={v.id} className="inline-flex h-8 items-center gap-1 rounded-md bg-secondary pr-1 pl-2.5">
          {v.name}
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label={`Remove ${v.name}`}
            onClick={() => onChange(value.filter((o) => o.id !== v.id))}
          >
            <X />
          </Button>
        </span>
      ))}
      {(multiple || value.length === 0) && (
        <Popover open={open} onOpenChange={setOpen}>
          <PopoverTrigger asChild>
            <Button id={id} type="button" variant="outline" size="sm" className="font-normal text-muted-foreground">
              Choose {label.toLowerCase()}
              <ChevronsUpDown />
            </Button>
          </PopoverTrigger>
          <PopoverContent className="w-64 p-0" align="start">
            <Command shouldFilter={false}>
              <CommandInput placeholder="Search" value={term} onValueChange={setTerm} />
              <CommandList>
                <CommandEmpty>{isFetching ? "Searching" : "No matches"}</CommandEmpty>
                {options.map((o) => (
                  <CommandItem
                    key={o.id}
                    value={o.id}
                    onSelect={() => {
                      onChange([...value, { id: o.id, name: o.name }]);
                      setOpen(false);
                      setTerm("");
                    }}
                  >
                    {o.name}
                  </CommandItem>
                ))}
              </CommandList>
            </Command>
          </PopoverContent>
        </Popover>
      )}
    </div>
  );
}
