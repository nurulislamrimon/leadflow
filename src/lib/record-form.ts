import { z } from "zod";
import type { AnyRecord, CustomField, Entity, Named, Settings, Stage } from "@/lib/api";
import { isCurrency, minorToText, textToMinor } from "@/lib/format";
import { type FormField, records } from "@/lib/records";

export interface FormValues {
  fields: Record<string, string>;
  links: Record<string, Named[]>;
  tags: string;
  custom: Record<string, string>;
}

const isLink = (f: FormField) => f.type === "company" || f.type === "contact" || f.type === "contacts";

/** Quick feedback while typing. The Rust core validates everything again. */
export function formSchema(entity: Entity) {
  return z
    .object({
      fields: z.record(z.string(), z.string()),
      links: z.record(z.string(), z.array(z.object({ id: z.string(), name: z.string() }))),
      tags: z.string(),
      custom: z.record(z.string(), z.string()),
    })
    .superRefine(({ fields }, ctx) => {
      const fail = (key: string, message: string) => ctx.addIssue({ code: "custom", path: ["fields", key], message });
      for (const f of records[entity].form) {
        if (isLink(f)) continue;
        const value = (fields[f.key] ?? "").trim();
        if (!value) {
          if (f.required) fail(f.key, `${f.label} is required.`);
        } else if (f.type === "email" && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)) {
          fail(f.key, "Enter a valid email address.");
        } else if (f.type === "number" && !(/^\d+$/.test(value) && Number(value) <= 100)) {
          fail(f.key, "Enter a whole number from 0 to 100.");
        } else if (f.key === "currency" && !isCurrency(value)) {
          fail(f.key, "Enter a currency code such as USD.");
        } else if (f.type === "money") {
          const currency = (fields.currency ?? "").trim().toUpperCase();
          if (isCurrency(currency) && textToMinor(value, currency) === null) fail(f.key, `Enter an amount in ${currency}.`);
        }
      }
    });
}

export function toFormValues(
  entity: Entity,
  record: AnyRecord | null,
  defaults: { settings: Settings; stages: Stage[]; custom: Record<string, string>; customFields: CustomField[] },
): FormValues {
  const raw = (record ?? {}) as unknown as Record<string, unknown>;
  const fields: Record<string, string> = {};
  const links: Record<string, Named[]> = {};
  for (const f of records[entity].form) {
    if (f.type === "contacts") links[f.key] = (raw.contacts as Named[] | undefined) ?? [];
    else if (isLink(f)) {
      const id = raw[`${f.key}_id`];
      links[f.key] = id ? [{ id: String(id), name: String(raw[`${f.key}_name`] ?? "") }] : [];
    } else if (f.type === "money") fields[f.key] = "";
    else fields[f.key] = raw[f.key] == null ? "" : String(raw[f.key]);
  }
  if (record && "value_minor" in record) fields.value = minorToText(record.value_minor, record.currency);
  if (!record) {
    if (entity === "contact") fields.status = "active";
    if (entity === "lead") Object.assign(fields, { status: "new", priority: "medium" });
    if (entity === "deal") {
      Object.assign(fields, {
        stage_id: defaults.stages[0]?.id ?? "",
        probability: String(defaults.stages[0]?.probability ?? ""),
        currency: defaults.settings.default_currency,
        owner: defaults.settings.owner_name,
      });
    }
  }
  return {
    fields,
    links,
    tags: record?.tags.join(", ") ?? "",
    custom: Object.fromEntries(defaults.customFields.map((f) => [f.id, defaults.custom[f.id] ?? ""])),
  };
}

/** Saving replaces the record, so values the form does not show are carried over from `record`. */
export function toInput(entity: Entity, record: AnyRecord | null, values: FormValues): Record<string, unknown> {
  const input: Record<string, unknown> = { ...record };
  for (const f of records[entity].form) {
    const value = (values.fields[f.key] ?? "").trim();
    const linked = values.links[f.key] ?? [];
    if (f.type === "contacts") input.contact_ids = linked.map((c) => c.id);
    else if (isLink(f)) input[`${f.key}_id`] = linked[0]?.id ?? null;
    else if (f.type === "money")
      input.value_minor = value ? textToMinor(value, (values.fields.currency ?? "").trim().toUpperCase()) : 0;
    else if (f.type === "number") input[f.key] = value ? Number(value) : null;
    else input[f.key] = value || null;
  }
  input.tags = values.tags.split(",").map((t) => t.trim()).filter(Boolean);
  input.custom = values.custom;
  return input;
}
