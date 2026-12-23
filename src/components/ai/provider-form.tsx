import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";
import { Choice } from "@/components/choice";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { providerKinds } from "@/lib/ai";
import { api, type Provider, type ProviderKind } from "@/lib/api";
import { useAction } from "@/lib/hooks";

const schema = z.object({
  kind: z.custom<ProviderKind>(),
  name: z.string().trim().min(1, "Name is required."),
  base_url: z.string(),
  api_key: z.string(),
  remove_key: z.boolean(),
  timeout_secs: z.number("Enter a number of seconds.").int().min(5, "At least 5 seconds.").max(900, "At most 900 seconds."),
  enabled: z.boolean(),
});

interface Props {
  provider: Provider | null;
  onClose: () => void;
  onSaved: (id: string) => void;
}

export function ProviderForm({ provider, onClose, onSaved }: Props) {
  const { register, control, handleSubmit, watch, setValue, formState } = useForm({
    resolver: zodResolver(schema),
    defaultValues: {
      kind: provider?.kind ?? "openai",
      name: provider?.name ?? providerKinds.openai.label,
      base_url: provider?.base_url ?? providerKinds.openai.url,
      api_key: "",
      remove_key: false,
      timeout_secs: provider?.timeout_secs ?? 120,
      enabled: provider?.enabled ?? true,
    },
  });
  const save = useAction(
    ({ remove_key, api_key, ...values }: z.infer<typeof schema>) =>
      api.saveProvider(provider?.id ?? null, { ...values, api_key: remove_key ? "" : api_key.trim() || null }),
    "Provider saved",
  );
  const kind = providerKinds[watch("kind")];
  const { errors } = formState;
  const submit = handleSubmit((values) =>
    save.mutate(values, {
      onSuccess: (id) => {
        onClose();
        onSaved(id);
      },
    }),
  );

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{provider ? `Edit ${provider.name}` : "Add provider"}</DialogTitle>
          <DialogDescription>You use your own account with the provider, which bills you directly.</DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate autoComplete="off" className="space-y-3.5">
          <div className="grid grid-cols-2 gap-4">
            <div className="space-y-1.5">
              <Label htmlFor="provider-kind">Service</Label>
              <Controller
                control={control}
                name="kind"
                render={({ field }) => (
                  <Choice
                    id="provider-kind"
                    label="Service"
                    className="w-full"
                    value={field.value}
                    options={Object.entries(providerKinds).map(([value, k]) => ({ value, label: k.label }))}
                    onChange={(value) => {
                      const next = value as ProviderKind;
                      field.onChange(next);
                      setValue("base_url", providerKinds[next].url);
                      if (!provider) setValue("name", providerKinds[next].label);
                    }}
                  />
                )}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="provider-name">Name</Label>
              <Input id="provider-name" aria-invalid={Boolean(errors.name)} {...register("name")} />
              {errors.name && <p className="text-xs text-destructive">{errors.name.message}</p>}
            </div>
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="provider-key">API key{kind.needsKey ? "" : " (optional)"}</Label>
            <Input
              id="provider-key"
              type="password"
              autoComplete="off"
              spellCheck={false}
              disabled={watch("remove_key")}
              placeholder={provider?.has_key ? "Saved. Type a new key to replace it" : ""}
              {...register("api_key")}
            />
            <p className="text-xs text-muted-foreground">
              Kept in this computer's secure credential store, never in the database. If you change the server, enter the key again.
            </p>
            {provider?.has_key && (
              <Controller
                control={control}
                name="remove_key"
                render={({ field }) => (
                  <Label className="font-normal">
                    <Checkbox checked={field.value} onCheckedChange={(v) => field.onChange(v === true)} /> Remove the saved key
                  </Label>
                )}
              />
            )}
          </div>
          <div className="grid grid-cols-[1fr_8rem] gap-4">
            <div className="space-y-1.5">
              <Label htmlFor="provider-url">Server address</Label>
              <Input id="provider-url" placeholder="https://" spellCheck={false} {...register("base_url")} />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="provider-timeout">Timeout, seconds</Label>
              <Input id="provider-timeout" type="number" aria-invalid={Boolean(errors.timeout_secs)} {...register("timeout_secs", { valueAsNumber: true })} />
              {errors.timeout_secs && <p className="text-xs text-destructive">{errors.timeout_secs.message}</p>}
            </div>
          </div>
          <Controller
            control={control}
            name="enabled"
            render={({ field }) => (
              <Label className="font-normal">
                <Checkbox checked={field.value} onCheckedChange={(v) => field.onChange(v === true)} /> Allow requests to this provider
              </Label>
            )}
          />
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
