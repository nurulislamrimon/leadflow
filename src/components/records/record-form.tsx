import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery } from "@tanstack/react-query";
import { useId } from "react";
import { Controller, useForm } from "react-hook-form";
import { Choice } from "@/components/choice";
import { RecordPicker } from "@/components/records/record-picker";
import { ErrorState } from "@/components/states";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { type AnyRecord, api, type CustomField, type Entity, type Lookups, type Settings, type Stage } from "@/lib/api";
import { label } from "@/lib/format";
import { useAction, useLookups, useSettings, useStages } from "@/lib/hooks";
import { type FormValues, formSchema, toFormValues, toInput } from "@/lib/record-form";
import { type FormField, records } from "@/lib/records";

interface Props {
  entity: Entity;
  /** The record to edit, or null to create one. */
  record: AnyRecord | null;
  onClose: () => void;
  onSaved?: (id: string) => void;
}

export function RecordForm(props: Props) {
  const { entity, record, onClose } = props;
  const settings = useSettings();
  const stages = useStages();
  const lookups = useLookups();
  const custom = useQuery({
    queryKey: ["custom", record?.id],
    queryFn: () => api.customValues(record?.id ?? ""),
    enabled: record !== null,
  });
  const failed = [settings, stages, lookups, custom].find((q) => q.isError);
  const ready = settings.data && stages.data && lookups.data && (record === null || custom.data);

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{record ? `Edit ${record.name}` : `New ${records[entity].singular}`}</DialogTitle>
          <DialogDescription className="sr-only">Record details</DialogDescription>
        </DialogHeader>
        {failed?.error ? (
          <ErrorState error={failed.error} retry={() => void failed.refetch()} />
        ) : ready ? (
          <Fields {...props} settings={settings.data} stages={stages.data} lookups={lookups.data} custom={custom.data ?? {}} />
        ) : (
          <Skeleton className="h-64" />
        )}
      </DialogContent>
    </Dialog>
  );
}

interface FieldsProps extends Props {
  settings: Settings;
  stages: Stage[];
  lookups: Lookups;
  custom: Record<string, string>;
}

function Fields({ entity, record, onClose, onSaved, settings, stages, lookups, custom }: FieldsProps) {
  const formId = useId();
  const customFields = lookups.custom_fields.filter((f) => f.entity === entity);
  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema(entity)),
    defaultValues: toFormValues(entity, record, { settings, stages, custom, customFields }),
  });
  const save = useAction(
    (values: FormValues) => api.save(entity, record?.id ?? null, toInput(entity, record, values)),
    `${label(records[entity].singular)} saved`,
  );
  const submit = form.handleSubmit((values) =>
    save.mutate(values, {
      onSuccess: (id) => {
        onClose();
        onSaved?.(id);
      },
    }),
  );

  const control = (f: FormField, id: string, invalid: boolean) => {
    const name = `fields.${f.key}` as const;
    const aria = { "aria-invalid": invalid, "aria-describedby": invalid ? `${id}-error` : undefined };
    switch (f.type) {
      case "textarea":
        return <Textarea id={id} rows={3} {...aria} {...form.register(name)} />;
      case "select":
      case "stage":
        return (
          <Controller
            control={form.control}
            name={name}
            render={({ field }) => (
              <Choice
                id={id}
                label={f.label}
                className="w-full"
                value={field.value ?? null}
                none={f.required ? undefined : "Not set"}
                options={
                  f.type === "stage"
                    ? stages.map((s) => ({ value: s.id, label: s.name }))
                    : (f.options ?? []).map((o) => ({ value: o, label: label(o) }))
                }
                onChange={(value) => {
                  field.onChange(value ?? "");
                  const stage = f.type === "stage" && stages.find((s) => s.id === value);
                  if (stage) form.setValue("fields.probability", String(stage.probability));
                }}
              />
            )}
          />
        );
      case "company":
      case "contact":
      case "contacts":
        return (
          <Controller
            control={form.control}
            name={`links.${f.key}`}
            render={({ field }) => (
              <RecordPicker
                id={id}
                label={f.label}
                entity={f.type === "company" ? "company" : "contact"}
                multiple={f.type === "contacts"}
                value={field.value ?? []}
                onChange={field.onChange}
              />
            )}
          />
        );
      default:
        return (
          <Input
            id={id}
            type={f.type === "date" ? "date" : "text"}
            inputMode={f.type === "number" ? "numeric" : f.type === "money" ? "decimal" : undefined}
            list={f.type === "source" ? `${formId}-sources` : undefined}
            {...aria}
            {...form.register(name)}
          />
        );
    }
  };

  return (
    <form onSubmit={submit} noValidate className="grid grid-cols-2 gap-x-4 gap-y-3.5">
      {records[entity].form.map((f) => {
        const id = `${formId}-${f.key}`;
        const error = form.formState.errors.fields?.[f.key]?.message;
        return (
          <div key={f.key} className={f.wide ? "col-span-2 space-y-1.5" : "space-y-1.5"}>
            <Label htmlFor={id}>{f.label}</Label>
            {control(f, id, Boolean(error))}
            {error && (
              <p id={`${id}-error`} className="text-xs text-destructive">
                {error}
              </p>
            )}
          </div>
        );
      })}
      <div className="col-span-2 space-y-1.5">
        <Label htmlFor={`${formId}-tags`}>Tags</Label>
        <Input id={`${formId}-tags`} placeholder="Separate with commas" {...form.register("tags")} />
      </div>
      {customFields.map((f: CustomField) => (
        <div key={f.id} className="space-y-1.5">
          <Label htmlFor={`${formId}-${f.id}`}>{f.name}</Label>
          <Input
            id={`${formId}-${f.id}`}
            type={f.kind === "date" ? "date" : "text"}
            inputMode={f.kind === "number" ? "decimal" : undefined}
            {...form.register(`custom.${f.id}`)}
          />
        </div>
      ))}
      <datalist id={`${formId}-sources`}>
        {lookups.sources.map((s) => (
          <option key={s.id} value={s.name} />
        ))}
      </datalist>
      <DialogFooter className="col-span-2 mt-2">
        <Button type="button" variant="outline" size="sm" onClick={onClose}>
          Cancel
        </Button>
        <Button type="submit" size="sm" disabled={save.isPending}>
          {save.isPending ? "Saving" : "Save"}
        </Button>
      </DialogFooter>
    </form>
  );
}
