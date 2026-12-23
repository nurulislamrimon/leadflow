import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { lazy, Suspense } from "react";
import { createMemoryRouter, Navigate, type RouteObject, RouterProvider } from "react-router";
import { Toaster } from "sonner";
import { Shell } from "@/components/layout/shell";
import { EmptyState, ErrorState } from "@/components/states";
import { api, type Entity } from "@/lib/api";
import { bottomNav, entityPath, mainNav } from "@/lib/nav";
import { CrmPage } from "@/pages/crm";
import { OverviewPage } from "@/pages/overview";
import { PlannedPage } from "@/pages/planned";
import { RecordsPage } from "@/pages/records";

const ProvidersPage = lazy(() => import("@/pages/providers").then((m) => ({ default: m.ProvidersPage })));
const SettingsPage = lazy(() => import("@/pages/settings").then((m) => ({ default: m.SettingsPage })));

export const routes: RouteObject[] = [
  {
    element: <Shell />,
    errorElement: (
      <EmptyState title="This page stopped working">Your data is safe. Restart LeadFlow AI to continue.</EmptyState>
    ),
    children: [
      { path: "/", element: <OverviewPage /> },
      { path: "/crm", element: <CrmPage /> },
      ...(Object.entries(entityPath) as [Entity, string][]).map(([entity, path]) => ({
        path,
        element: <RecordsPage key={entity} entity={entity} />,
      })),
      {
        path: "/providers",
        element: (
          <Suspense>
            <ProvidersPage />
          </Suspense>
        ),
      },
      {
        path: "/settings",
        element: (
          <Suspense>
            <SettingsPage />
          </Suspense>
        ),
      },
      ...[...mainNav, ...bottomNav].filter((n) => n.planned).map((n) => ({ path: n.path, element: <PlannedPage item={n} /> })),
      { path: "*", element: <Navigate to="/" replace /> },
    ],
  },
];

export const createQueryClient = () =>
  new QueryClient({
    // Data is local: failures are real, and nothing changes behind the app's back.
    defaultOptions: { queries: { retry: false, networkMode: "always", refetchOnWindowFocus: false }, mutations: { networkMode: "always" } },
  });

function Root({ router }: { router: ReturnType<typeof createMemoryRouter> }) {
  const { data, error, refetch } = useQuery({ queryKey: ["app-info"], queryFn: api.appInfo });
  if (error) return <ErrorState error={error} retry={() => void refetch()} />;
  if (data?.startup_error) return <EmptyState title="LeadFlow AI could not open its database">{data.startup_error}</EmptyState>;
  return data ? <RouterProvider router={router} /> : null;
}

export function App({ initialPath = "/" }: { initialPath?: string }) {
  return (
    <QueryClientProvider client={createQueryClient()}>
      <Root router={createMemoryRouter(routes, { initialEntries: [initialPath] })} />
      <Toaster position="bottom-right" />
    </QueryClientProvider>
  );
}
