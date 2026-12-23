import { useQuery } from "@tanstack/react-query";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { type ReactNode, useState } from "react";
import { Choice } from "@/components/choice";
import { Confirm } from "@/components/confirm";
import { PageHeader } from "@/components/states";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, type CustomField, type Entity, type FieldKind, type Settings, type Stage, type StageInput } from "@/lib/api";
import { isCurrency, label } from "@/lib/format";
import { useAction, useLookups, useSettings, useStages } from "@/lib/hooks";

const choices = (values: string[]) => values.map((v) => ({ value: v, label: label(v) }));

function Section({ title, description, children }: { title: string; description: string; children: ReactNode }) {
  return (
    <section className="grid gap-6 border-b py-6 lg:grid-cols-[14rem_1fr]">
      <div>
        <h2 className="font-semibold">{title}</h2>
        <p className="mt-1 text-muted-foreground">{description}</p>
      </div>
      <div className="max-w-xl space-y-4">{children}</div>
    </section>
  );
}

export function SettingsPage() {
  const { data: settings } = useSettings();
  const { data: stages } = useStages();
  const { data: info } = useQuery({ queryKey: ["app-info"], queryFn: api.appInfo });
  return (
    <>
      <PageHeader title="Settings" />
      <div className="min-h-0 flex-1 overflow-y-auto px-5">
        {settings && <General initial={settings} />}
        {/* Remounts after a save, so new stages pick up their real ids. */}
        {stages && <Pipeline key={stages.map((s) => s.id).join()} initial={stages} />}
        <CustomFields />
        <p className="py-6 text-muted-foreground">LeadFlow AI {info?.version}</p>
      </div>
    </>
  );
}

function General({ initial }: { initial: Settings }) {
  const [form, setForm] = useState(initial);
  const save = useAction(api.updateSettings, "Settings saved");
  const currencyOk = isCurrency(form.default_currency);
  return (
    <Section title="General" description="Used across the app and as defaults for new deals.">
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          save.mutate(form, { onSuccess: setForm });
        }}
      >
        <div className="space-y-1.5">
          <Label htmlFor="workspace">Workspace name</Label>
          <Input id="workspace" value={form.workspace_name} onChange={(e) => setForm({ ...form, workspace_name: e.target.value })} />
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="owner">Your name</Label>
          <Input id="owner" value={form.owner_name} onChange={(e) => setForm({ ...form, owner_name: e.target.value })} />
        </div>
        <div className="flex gap-4">
          <div className="space-y-1.5">
            <Label htmlFor="currency">Default currency</Label>
            <Input
              id="currency"
              className="w-28 uppercase"
              maxLength={3}
              aria-invalid={!currencyOk}
              value={form.default_currency}
              onChange={(e) => setForm({ ...form, default_currency: e.target.value })}
            />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="theme">Theme</Label>
            <Choice
              id="theme"
              label="Theme"
              className="w-36"
              value={form.theme}
              options={choices(["light", "dark", "system"])}
              onChange={(theme) => theme && setForm({ ...form, theme: theme as Settings["theme"] })}
            />
          </div>
        </div>
        <Button size="sm" type="submit" disabled={save.isPending || !currencyOk || !form.workspace_name.trim()}>
          Save
        </Button>
      </form>
    </Section>
  );
}

function Pipeline({ initial }: { initial: Stage[] }) {
  const [stages, setStages] = useState<(StageInput & { key: string })[]>(initial.map((s) => ({ ...s, key: s.id })));
  const save = useAction((input: typeof stages) => api.saveStages(input.map(({ key: _, ...s }) => s)), "Pipeline saved");
  const update = (i: number, change: Partial<StageInput>) => setStages(stages.map((s, j) => (j === i ? { ...s, ...change } : s)));
  const swap = (i: number, j: number) => {
    const next = [...stages];
    const [a, b] = [next[i], next[j]];
    if (a && b) {
      next[i] = b;
      next[j] = a;
      setStages(next);
    }
  };
  return (
    <Section title="Pipeline" description="Stages a deal moves through, with the default chance of winning at each.">
      <ul className="space-y-2">
        {stages.map((s, i) => (
          <li key={s.key} className="flex items-center gap-2">
            <Input className="h-8" aria-label={`Stage ${i + 1} name`} value={s.name} onChange={(e) => update(i, { name: e.target.value })} />
            <Choice label={`Stage ${i + 1} type`} className="w-24" value={s.kind} options={choices(["open", "won", "lost"])} onChange={(kind) => kind && update(i, { kind: kind as Stage["kind"] })} />
            <Input
              className="h-8 w-20"
              type="number"
              min={0}
              max={100}
              aria-label={`Stage ${i + 1} probability, percent`}
              value={s.probability}
              onChange={(e) => update(i, { probability: Math.min(100, Math.max(0, Math.trunc(Number(e.target.value)))) })}
            />
            <Button size="icon-xs" variant="ghost" aria-label={`Move ${s.name} up`} disabled={i === 0} onClick={() => swap(i, i - 1)}>
              <ArrowUp />
            </Button>
            <Button size="icon-xs" variant="ghost" aria-label={`Move ${s.name} down`} disabled={i === stages.length - 1} onClick={() => swap(i, i + 1)}>
              <ArrowDown />
            </Button>
            <Button size="icon-xs" variant="ghost" aria-label={`Remove ${s.name}`} onClick={() => setStages(stages.filter((_, j) => j !== i))}>
              <Trash2 />
            </Button>
          </li>
        ))}
      </ul>
      <div className="flex gap-2">
        <Button size="sm" disabled={save.isPending || stages.some((s) => !s.name.trim())} onClick={() => save.mutate(stages)}>
          Save pipeline
        </Button>
        <Button size="sm" variant="outline" onClick={() => setStages([...stages, { key: crypto.randomUUID(), id: null, name: "", kind: "open", probability: 0 }])}>
          <Plus /> Add stage
        </Button>
      </div>
    </Section>
  );
}

function CustomFields() {
  const { data } = useLookups();
  const [entity, setEntity] = useState<Entity>("company");
  const [name, setName] = useState("");
  const [kind, setKind] = useState<FieldKind>("text");
  const [deleting, setDeleting] = useState<CustomField | null>(null);
  const create = useAction(() => api.createCustomField(entity, name, kind), "Field added");
  const remove = useAction(api.deleteCustomField, "Field deleted");
  return (
    <Section title="Custom fields" description="Extra details to keep on companies, contacts, leads or deals.">
      <ul className="divide-y">
        {data?.custom_fields.map((f) => (
          <li key={f.id} className="flex items-center gap-3 py-1.5">
            <span className="flex-1 truncate">{f.name}</span>
            <span className="text-muted-foreground">
              {label(f.entity)}, {f.kind}
            </span>
            <Button size="icon-xs" variant="ghost" aria-label={`Delete field ${f.name}`} onClick={() => setDeleting(f)}>
              <Trash2 />
            </Button>
          </li>
        ))}
      </ul>
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          create.mutate(undefined, { onSuccess: () => setName("") });
        }}
      >
        <Input className="h-8" aria-label="Field name" placeholder="Field name" value={name} onChange={(e) => setName(e.target.value)} />
        <Choice label="Record type" value={entity} options={choices(["company", "contact", "lead", "deal"])} onChange={(v) => v && setEntity(v as Entity)} />
        <Choice label="Field type" value={kind} options={choices(["text", "number", "date", "url"])} onChange={(v) => v && setKind(v as FieldKind)} />
        <Button size="sm" type="submit" variant="outline" disabled={!name.trim() || create.isPending}>
          Add
        </Button>
      </form>
      <Confirm open={deleting !== null} title={`Delete "${deleting?.name}"?`} action="Delete field" onClose={() => setDeleting(null)} onConfirm={() => deleting && remove.mutate(deleting.id)}>
        Every value saved in this field is deleted too. This cannot be undone.
      </Confirm>
    </Section>
  );
}
