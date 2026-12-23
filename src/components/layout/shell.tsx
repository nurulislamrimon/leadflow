import { useCallback, useEffect, useState } from "react";
import { Outlet } from "react-router";
import { CommandMenu } from "@/components/layout/command-menu";
import { Sidebar } from "@/components/layout/sidebar";
import { useSettings, useShortcut } from "@/lib/hooks";

export function Shell() {
  const [searching, setSearching] = useState(false);
  const { data: settings } = useSettings();
  useShortcut("k", useCallback(() => setSearching((s) => !s), []));

  const theme = settings?.theme ?? "light";
  useEffect(() => {
    const system = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () =>
      document.documentElement.classList.toggle("dark", theme === "dark" || (theme === "system" && system.matches));
    apply();
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [theme]);

  return (
    <div className="flex h-full">
      <Sidebar onSearch={() => setSearching(true)} />
      <main className="flex min-w-0 flex-1 flex-col">
        <Outlet />
      </main>
      {searching && <CommandMenu onClose={() => setSearching(false)} />}
    </div>
  );
}
