import { EmptyState, PageHeader } from "@/components/states";
import type { NavItem } from "@/lib/nav";

export function PlannedPage({ item }: { item: NavItem }) {
  return (
    <>
      <PageHeader title={item.label} />
      <EmptyState title="Not available in this version">Planned: {item.planned}</EmptyState>
    </>
  );
}
