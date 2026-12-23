import { useQuery, useQueryClient } from "@tanstack/react-query";
import { MoreHorizontal, Plus } from "lucide-react";
import { useState } from "react";
import { ModelForm } from "@/components/ai/model-form";
import { ProviderForm } from "@/components/ai/provider-form";
import { TryModel } from "@/components/ai/try-model";
import { Confirm } from "@/components/confirm";
import { EmptyState, ErrorState, PageHeader } from "@/components/states";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { providerKinds } from "@/lib/ai";
import { api, type Model, type Provider } from "@/lib/api";
import { dateTime, usd } from "@/lib/format";
import { useAction } from "@/lib/hooks";

type Open =
  | { type: "provider"; provider: Provider | null }
  | { type: "delete"; provider: Provider }
  | { type: "model"; provider: Provider; model: Model | null }
  | { type: "try"; model: Model };

export function ProvidersPage() {
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers });
  const models = useQuery({ queryKey: ["models"], queryFn: api.models });
  const [open, setOpen] = useState<Open | null>(null);
  const client = useQueryClient();
  const refresh = () => void client.invalidateQueries();
  const test = useAction(api.testProvider, (found) => `Connected. ${found.length} models on offer.`);
  const check = (id: string) => test.mutate(id, { onError: refresh });
  const remove = useAction(api.deleteProvider, "Provider deleted");
  const failed = providers.error ? providers : models;
  const add = () => setOpen({ type: "provider", provider: null });
  const close = () => setOpen(null);

  return (
    <>
      <PageHeader title="AI Providers">
        <Button size="sm" onClick={add}>
          <Plus /> Add provider
        </Button>
      </PageHeader>
      <div className="min-h-0 flex-1 overflow-y-auto px-5">
        {failed.error ? (
          <ErrorState error={failed.error} retry={() => void failed.refetch()} />
        ) : !providers.data || !models.data ? (
          <Skeleton className="mt-5 h-40" />
        ) : providers.data.length === 0 ? (
          <EmptyState
            title="No AI provider connected"
            action={
              <Button size="sm" variant="outline" onClick={add}>
                Add provider
              </Button>
            }
          >
            Connect OpenAI, Anthropic, Gemini, DeepSeek, OpenRouter, Ollama or a compatible server with your own key.
          </EmptyState>
        ) : (
          <>
            {providers.data.map((p) => (
              <ProviderSection
                key={p.id}
                provider={p}
                models={models.data.filter((m) => m.provider_id === p.id)}
                testing={test.isPending && test.variables === p.id}
                onTest={() => check(p.id)}
                onOpen={setOpen}
              />
            ))}
            <Usage />
          </>
        )}
      </div>
      {open?.type === "provider" && <ProviderForm provider={open.provider} onClose={close} onSaved={check} />}
      {open?.type === "model" && <ModelForm provider={open.provider} model={open.model} models={models.data ?? []} onClose={close} />}
      {open?.type === "try" && <TryModel model={open.model} onClose={close} />}
      <Confirm
        open={open?.type === "delete"}
        title={`Delete ${open?.type === "delete" ? open.provider.name : "provider"}?`}
        action="Delete provider"
        onClose={close}
        onConfirm={() => open?.type === "delete" && remove.mutate(open.provider.id)}
      >
        Its models and saved API key are removed from this computer. Past usage stays in your reports.
      </Confirm>
    </>
  );
}

function Health({ provider, testing }: { provider: Provider; testing: boolean }) {
  if (testing) return <span className="text-muted-foreground">Checking the connection</span>;
  if (!provider.enabled) return <span className="text-muted-foreground">Turned off</span>;
  if (provider.last_error) return <span className="text-destructive">{provider.last_error}</span>;
  if (provider.last_checked_at) return <span className="text-muted-foreground">Connected, checked {dateTime(provider.last_checked_at)}</span>;
  return <span className="text-muted-foreground">Not checked yet</span>;
}

interface SectionProps {
  provider: Provider;
  models: Model[];
  testing: boolean;
  onTest: () => void;
  onOpen: (open: Open) => void;
}

function ProviderSection({ provider, models, testing, onTest, onOpen }: SectionProps) {
  const setDefault = useAction(api.setDefaultModel, "Default model changed");
  const remove = useAction(api.deleteModel, "Model removed");
  return (
    <section aria-label={provider.name} className="border-b py-5">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 className="font-semibold">{provider.name}</h2>
          <p className="truncate text-muted-foreground">
            {providerKinds[provider.kind].label}, {provider.base_url}
          </p>
          <p>
            <Health provider={provider} testing={testing} />
          </p>
        </div>
        <div className="flex shrink-0 gap-2">
          <Button size="sm" variant="outline" disabled={testing} onClick={onTest}>
            Test connection
          </Button>
          <Button size="sm" variant="outline" onClick={() => onOpen({ type: "model", provider, model: null })}>
            <Plus /> Add model
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button size="icon-sm" variant="ghost" aria-label={`More actions for ${provider.name}`}>
                <MoreHorizontal />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem onSelect={() => onOpen({ type: "provider", provider })}>Edit</DropdownMenuItem>
              <DropdownMenuItem variant="destructive" onSelect={() => onOpen({ type: "delete", provider })}>
                Delete
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      {models.length === 0 ? (
        <p className="mt-3 text-muted-foreground">Add a model to start using this provider.</p>
      ) : (
        <ul className="mt-3 divide-y border-t">
          {models.map((m) => (
            <li key={m.id} className="flex items-center gap-3 py-2">
              <div className="min-w-0 flex-1">
                <p className="flex items-center gap-2 truncate font-medium">
                  {m.name} {m.is_default && <Badge variant="secondary">Default</Badge>}
                </p>
                <p className="truncate text-muted-foreground">
                  {m.model}
                  {!m.supports_tools && ", no tools"}
                </p>
              </div>
              <span className="text-muted-foreground tabular-nums">
                {m.input_price !== null && m.output_price !== null
                  ? `${usd(m.input_price)} in, ${usd(m.output_price)} out per 1M tokens`
                  : "Price not set"}
              </span>
              <Button size="sm" variant="ghost" onClick={() => onOpen({ type: "try", model: m })}>
                Try
              </Button>
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button size="icon-sm" variant="ghost" aria-label={`More actions for ${m.name}`}>
                    <MoreHorizontal />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {!m.is_default && <DropdownMenuItem onSelect={() => setDefault.mutate(m.id)}>Make default</DropdownMenuItem>}
                  <DropdownMenuItem onSelect={() => onOpen({ type: "model", provider, model: m })}>Edit</DropdownMenuItem>
                  <DropdownMenuItem variant="destructive" onSelect={() => remove.mutate(m.id)}>
                    Remove
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function Usage() {
  const { data } = useQuery({ queryKey: ["ai-usage"], queryFn: () => api.aiUsage(30) });
  if (!data?.length) return null;
  const unpriced = data.reduce((sum, u) => sum + u.unpriced, 0);
  return (
    <section aria-label="Usage" className="py-5">
      <h2 className="font-semibold">Last 30 days</h2>
      <table className="mt-3 w-full tabular-nums">
        <thead className="text-left text-muted-foreground">
          <tr className="border-b [&>th]:py-1.5 [&>th]:font-normal">
            <th>Model</th>
            <th className="text-right">Requests</th>
            <th className="text-right">Failed</th>
            <th className="text-right">Tokens in</th>
            <th className="text-right">Tokens out</th>
            <th className="text-right">Estimated cost</th>
          </tr>
        </thead>
        <tbody>
          {data.map((u) => (
            <tr key={`${u.provider_name}/${u.model}`} className="border-b [&>td]:py-1.5">
              <td>
                {u.model} <span className="text-muted-foreground">{u.provider_name}</span>
              </td>
              <td className="text-right">{u.requests}</td>
              <td className="text-right">{u.failed}</td>
              <td className="text-right">{u.input_tokens.toLocaleString()}</td>
              <td className="text-right">{u.output_tokens.toLocaleString()}</td>
              <td className="text-right">{u.unpriced > 0 && u.cost_micros === 0 ? "Unknown" : usd(u.cost_micros)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {unpriced > 0 && (
        <p className="mt-2 text-muted-foreground">
          {unpriced} {unpriced === 1 ? "request is" : "requests are"} not in the cost because the model had no price set.
        </p>
      )}
    </section>
  );
}
