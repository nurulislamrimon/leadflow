import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery } from "@tanstack/react-query";
import { useId } from "react";
import { Controller, useForm } from "react-hook-form";
import { Choice } from "@/components/choice";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { blankModel, type ModelForm as Values, modelForm, modelInput, modelSchema } from "@/lib/ai";
import { api, type Model, type Provider } from "@/lib/api";
import { useAction } from "@/lib/hooks";

const capabilities = [
  ["supports_tools", "Tools", "Needed by agents that look things up or change records."],
  ["supports_structured", "Structured output", "When off, the format is described in the prompt instead."],
  ["supports_streaming", "Streaming", "Shows the answer while it is being written."],
  ["supports_temperature", "Temperature", "Many reasoning models reject this setting."],
] as const;

const numbers = [
  ["input_price", "Input price"],
  ["cached_input_price", "Cached input price"],
  ["output_price", "Output price"],
  ["context_window", "Context window, tokens"],
  ["max_output_tokens", "Longest answer, tokens"],
] as const;

interface Props {
  provider: Provider;
  /** The model to edit, or null to add one. */
  model: Model | null;
  models: Model[];
  onClose: () => void;
}

export function ModelForm({ provider, model, models, onClose }: Props) {
  const id = useId();
  const offered = useQuery({
    queryKey: ["remote-models", provider.id],
    queryFn: () => api.testProvider(provider.id),
    enabled: model === null,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const { register, control, handleSubmit, reset, formState } = useForm<Values>({
    resolver: zodResolver(modelSchema),
    defaultValues: modelForm(model ?? blankModel),
  });
  const save = useAction((values: Values) => api.saveModel(model?.id ?? null, modelInput(provider.id, values)), "Model saved");
  const { errors } = formState;
  const field = register("model");

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>{model ? `Edit ${model.name}` : `Add a ${provider.name} model`}</DialogTitle>
          <DialogDescription>Check these against the provider's documentation. Not every provider reports them.</DialogDescription>
        </DialogHeader>
        <form noValidate className="space-y-4" onSubmit={handleSubmit((values) => save.mutate(values, { onSuccess: onClose }))}>
          <div className="grid grid-cols-2 gap-4">
            <div className="space-y-1.5">
              <Label htmlFor={`${id}-model`}>Model ID</Label>
              <Input
                id={`${id}-model`}
                list={`${id}-offered`}
                spellCheck={false}
                aria-invalid={Boolean(errors.model)}
                {...field}
                onChange={(e) => {
                  void field.onChange(e);
                  const known = offered.data?.find((m) => m.model === e.target.value);
                  if (known) reset(modelForm(known), { keepDefaultValues: true });
                }}
              />
              <datalist id={`${id}-offered`}>
                {offered.data?.map((m) => (
                  <option key={m.model} value={m.model}>
                    {m.name}
                  </option>
                ))}
              </datalist>
              {errors.model && <p className="text-xs text-destructive">{errors.model.message}</p>}
            </div>
            <div className="space-y-1.5">
              <Label htmlFor={`${id}-name`}>Name</Label>
              <Input id={`${id}-name`} placeholder="Same as the ID" {...register("name")} />
            </div>
          </div>
          {model === null && (
            <p role="status" className="text-xs text-muted-foreground">
              {offered.isFetching
                ? "Loading the models on offer"
                : offered.error
                  ? `The model list could not be loaded: ${offered.error.message} You can still type an ID.`
                  : `${offered.data?.length ?? 0} models on offer. Type to search, or enter any ID.`}
            </p>
          )}
          <fieldset className="grid grid-cols-2 gap-3">
            <legend className="mb-2 font-medium">What it supports</legend>
            {capabilities.map(([key, title, hint]) => (
              <Controller
                key={key}
                control={control}
                name={key}
                render={({ field: f }) => (
                  <Label className="items-start font-normal">
                    <Checkbox aria-label={title} checked={f.value} onCheckedChange={(v) => f.onChange(v === true)} />
                    <span>
                      {title}
                      <span className="mt-0.5 block text-xs text-muted-foreground">{hint}</span>
                    </span>
                  </Label>
                )}
              />
            ))}
          </fieldset>
          <fieldset className="grid grid-cols-3 gap-4">
            <legend className="mb-2 font-medium">Prices in US dollars per million tokens, and limits</legend>
            {numbers.map(([key, title]) => (
              <div key={key} className="space-y-1.5">
                <Label htmlFor={`${id}-${key}`}>{title}</Label>
                <Input id={`${id}-${key}`} inputMode="decimal" placeholder="Unknown" aria-invalid={Boolean(errors[key])} {...register(key)} />
                {errors[key] && <p className="text-xs text-destructive">{errors[key].message}</p>}
              </div>
            ))}
          </fieldset>
          <div className="space-y-1.5">
            <Label htmlFor={`${id}-fallback`}>If it is unavailable, use</Label>
            <Controller
              control={control}
              name="fallback_model_id"
              render={({ field: f }) => (
                <Choice
                  id={`${id}-fallback`}
                  label="Fallback model"
                  className="w-full"
                  none="Nothing, report the error"
                  value={f.value}
                  options={models.filter((m) => m.id !== model?.id).map((m) => ({ value: m.id, label: `${m.name} (${m.provider_name})` }))}
                  onChange={f.onChange}
                />
              )}
            />
            <p className="text-xs text-muted-foreground">Your prompts then go to that provider. You are told each time it happens.</p>
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" size="sm" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" size="sm" disabled={save.isPending}>
              {save.isPending ? "Saving" : "Save"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
