import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

const NONE = "__none__";

interface Props {
  value: string | null;
  onChange: (value: string | null) => void;
  options: { value: string; label: string }[];
  /** Label of the empty choice. Without it a value is mandatory. */
  none?: string;
  label: string;
  id?: string;
  className?: string;
}

export function Choice({ value, onChange, options, none, label, id, className }: Props) {
  return (
    <Select value={value || (none ? NONE : "")} onValueChange={(v) => onChange(v === NONE ? null : v)}>
      <SelectTrigger id={id} aria-label={label} size="sm" className={className}>
        <SelectValue placeholder={label} />
      </SelectTrigger>
      <SelectContent>
        {none && <SelectItem value={NONE}>{none}</SelectItem>}
        {options.map((o) => (
          <SelectItem key={o.value} value={o.value}>
            {o.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
