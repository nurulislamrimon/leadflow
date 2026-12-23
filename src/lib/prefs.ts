import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { Entity } from "@/lib/api";

interface Prefs {
  /** Column keys the user has hidden, per record type. */
  hidden: Partial<Record<Entity, string[]>>;
  dealView: "board" | "table";
  sidebarCollapsed: boolean;
  setHidden: (entity: Entity, columns: string[]) => void;
  setDealView: (view: "board" | "table") => void;
  toggleSidebar: () => void;
}

/** View preferences only. Anything that matters to the business lives in the database. */
export const usePrefs = create<Prefs>()(
  persist(
    (set) => ({
      hidden: {},
      dealView: "board",
      sidebarCollapsed: false,
      setHidden: (entity, columns) => set((s) => ({ hidden: { ...s.hidden, [entity]: columns } })),
      setDealView: (dealView) => set({ dealView }),
      toggleSidebar: () => set((s) => ({ sidebarCollapsed: !s.sidebarCollapsed })),
    }),
    { name: "leadflow-prefs" },
  ),
);
