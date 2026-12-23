import { cn } from "cn";
import { PanelLeft, Search } from "lucide-react";
import { NavLink } from "react-router";
import { Button } from "@/components/ui/button";
import { useSettings } from "@/lib/hooks";
import { bottomNav, mainNav, type NavItem } from "@/lib/nav";
import { usePrefs } from "@/lib/prefs";

function Item({ item, collapsed }: { item: NavItem; collapsed: boolean }) {
  return (
    <NavLink
      to={item.path}
      end={item.path === "/"}
      title={collapsed ? item.label : undefined}
      aria-label={item.label}
      className={({ isActive }) =>
        cn(
          "flex h-8 items-center gap-2.5 rounded-md px-2.5 outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
          item.planned && "text-muted-foreground",
          isActive && "bg-accent font-medium",
        )
      }
    >
      <item.icon aria-hidden className="size-4 shrink-0" strokeWidth={1.75} />
      {!collapsed && <span className="truncate">{item.label}</span>}
    </NavLink>
  );
}

export function Sidebar({ onSearch }: { onSearch: () => void }) {
  const { sidebarCollapsed: collapsed, toggleSidebar } = usePrefs();
  const { data: settings } = useSettings();
  return (
    <aside className={cn("flex shrink-0 flex-col border-r bg-sidebar", collapsed ? "w-14" : "w-56")}>
      <div className="flex h-13 items-center justify-between gap-2 px-3">
        {!collapsed && <span className="truncate pl-1 font-semibold">{settings?.workspace_name}</span>}
        <Button variant="ghost" size="icon-sm" aria-label="Toggle sidebar" onClick={toggleSidebar}>
          <PanelLeft />
        </Button>
      </div>
      <div className="px-2 pb-2">
        <Button
          variant="outline"
          size="sm"
          aria-label="Search"
          className="w-full justify-start px-2.5 font-normal text-muted-foreground"
          onClick={onSearch}
        >
          <Search />
          {!collapsed && (
            <>
              Search <kbd className="ml-auto font-sans text-xs">Ctrl K</kbd>
            </>
          )}
        </Button>
      </div>
      <nav aria-label="Main" className="flex-1 space-y-0.5 overflow-y-auto px-2">
        {mainNav.map((item) => (
          <Item key={item.path} item={item} collapsed={collapsed} />
        ))}
      </nav>
      <nav aria-label="Configuration" className="space-y-0.5 border-t p-2">
        {bottomNav.map((item) => (
          <Item key={item.path} item={item} collapsed={collapsed} />
        ))}
      </nav>
    </aside>
  );
}
