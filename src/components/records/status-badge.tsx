import { cn } from "cn";
import { label } from "@/lib/format";

const tones: Record<string, string> = {
  qualified: "bg-primary",
  converted: "bg-primary",
  won: "bg-primary",
  active: "bg-primary",
  high: "bg-destructive",
  do_not_contact: "bg-destructive",
  lost: "bg-destructive",
  researching: "bg-warning",
  medium: "bg-warning",
};

/** A coloured dot plus text, so status never depends on colour alone. */
export function StatusBadge({ value, tone = value }: { value: string; tone?: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
      <span aria-hidden className={cn("size-1.5 rounded-full", tones[tone] ?? "bg-muted-foreground/50")} />
      {label(value)}
    </span>
  );
}
