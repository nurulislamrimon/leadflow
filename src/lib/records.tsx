import type { ReactNode } from "react";
import { StatusBadge } from "@/components/records/status-badge";
import type { AnyRecord, Company, Contact, Deal, Entity, Lead } from "@/lib/api";
import { date, isOverdue, money } from "@/lib/format";

export interface Column {
  key: string;
  label: string;
  cell: (record: never) => ReactNode;
  sortable?: boolean;
  align?: "right";
  hiddenByDefault?: boolean;
}

export type FormFieldType =
  | "text"
  | "email"
  | "url"
  | "textarea"
  | "date"
  | "number"
  | "select"
  | "source"
  | "money"
  | "stage"
  | "company"
  | "contact"
  | "contacts";

export interface FormField {
  key: string;
  label: string;
  type: FormFieldType;
  options?: string[];
  required?: boolean;
  wide?: boolean;
}

export interface RecordConfig {
  singular: string;
  plural: string;
  empty: string;
  columns: Column[];
  form: FormField[];
  statuses?: string[];
  priorities?: string[];
  importable?: boolean;
}

const column = <T extends AnyRecord>(
  key: string,
  label: string,
  cell: (record: T) => ReactNode,
  options: Partial<Column> = {},
): Column => ({ key, label, cell: cell as Column["cell"], sortable: true, ...options });

const created = column<AnyRecord>("created_at", "Created", (r) => date(r.created_at));
const updated = column<AnyRecord>("updated_at", "Updated", (r) => date(r.updated_at), { hiddenByDefault: true });
const tags = column<AnyRecord>("tags", "Tags", (r) => r.tags.join(", "), { sortable: false });

const contactStatuses = ["active", "inactive", "do_not_contact"];
const leadStatuses = ["new", "researching", "qualified", "unqualified", "converted"];
const priorities = ["low", "medium", "high"];

/** The first column is always the record's name, which the table renders itself. */
export const records: Record<Entity, RecordConfig> = {
  company: {
    singular: "company",
    plural: "companies",
    empty: "Add the businesses you work with, or import them from a CSV file.",
    importable: true,
    columns: [
      column<Company>("industry", "Industry", (r) => r.industry),
      column<Company>("location", "Location", (r) => r.location),
      column<Company>("size", "Size", (r) => r.size),
      column<Company>("website", "Website", (r) => r.website?.replace(/^https?:\/\/(www\.)?|\/$/g, ""), {
        sortable: false,
      }),
      column<Company>("contact_count", "Contacts", (r) => r.contact_count, { align: "right" }),
      tags,
      created,
      updated,
    ],
    form: [
      { key: "name", label: "Company name", type: "text", required: true, wide: true },
      { key: "website", label: "Website", type: "url" },
      { key: "industry", label: "Industry", type: "text" },
      { key: "size", label: "Company size", type: "select", options: ["1-10", "11-50", "51-200", "201-1000", "1000+"] },
      { key: "location", label: "Location", type: "text" },
      { key: "linkedin_url", label: "LinkedIn", type: "url" },
      { key: "x_url", label: "X", type: "url" },
      { key: "facebook_url", label: "Facebook", type: "url" },
      { key: "description", label: "Description", type: "textarea", wide: true },
      { key: "opportunities", label: "Business opportunities", type: "textarea", wide: true },
    ],
  },
  contact: {
    singular: "contact",
    plural: "contacts",
    empty: "Add people one at a time, or import them from a CSV file.",
    importable: true,
    statuses: contactStatuses,
    columns: [
      column<Contact>("email", "Email", (r) => r.email),
      column<Contact>("company_name", "Company", (r) => r.company_name),
      column<Contact>("job_title", "Job title", (r) => r.job_title),
      column<Contact>("phone", "Phone", (r) => r.phone, { sortable: false }),
      column<Contact>("status", "Status", (r) => <StatusBadge value={r.status} />),
      column<Contact>("source", "Source", (r) => r.source, { hiddenByDefault: true }),
      column<Contact>("location", "Location", (r) => r.location, { hiddenByDefault: true }),
      tags,
      created,
      updated,
    ],
    form: [
      { key: "name", label: "Name", type: "text", required: true, wide: true },
      { key: "email", label: "Email", type: "email" },
      { key: "phone", label: "Phone", type: "text" },
      { key: "company", label: "Company", type: "company" },
      { key: "job_title", label: "Job title", type: "text" },
      { key: "status", label: "Status", type: "select", options: contactStatuses, required: true },
      { key: "source", label: "Lead source", type: "source" },
      { key: "linkedin_url", label: "LinkedIn", type: "url" },
      { key: "website", label: "Website", type: "url" },
      { key: "location", label: "Location", type: "text" },
    ],
  },
  lead: {
    singular: "lead",
    plural: "leads",
    empty: "Leads are prospects you have not qualified yet. Add one, or import contacts and create leads from them.",
    statuses: leadStatuses,
    priorities,
    columns: [
      column<Lead>("company_name", "Company", (r) => r.company_name),
      column<Lead>("contact_name", "Contact", (r) => r.contact_name),
      column<Lead>("status", "Status", (r) => <StatusBadge value={r.status} />),
      column<Lead>("score", "Score", (r) => r.score, { align: "right" }),
      column<Lead>("priority", "Priority", (r) => <StatusBadge value={r.priority} />),
      column<Lead>("next_follow_up_at", "Next follow-up", (r) => <DueDate value={r.next_follow_up_at} />),
      column<Lead>("last_interaction_at", "Last interaction", (r) => r.last_interaction_at && date(r.last_interaction_at), {
        hiddenByDefault: true,
      }),
      column<Lead>("source", "Source", (r) => r.source),
      tags,
      created,
      updated,
    ],
    form: [
      { key: "name", label: "Lead name", type: "text", required: true, wide: true },
      { key: "company", label: "Company", type: "company" },
      { key: "contact", label: "Contact", type: "contact" },
      { key: "status", label: "Status", type: "select", options: leadStatuses, required: true },
      { key: "priority", label: "Priority", type: "select", options: priorities, required: true },
      { key: "score", label: "Score (0-100)", type: "number" },
      { key: "source", label: "Lead source", type: "source" },
      { key: "next_follow_up_at", label: "Next follow-up", type: "date" },
      { key: "research", label: "Research", type: "textarea", wide: true },
    ],
  },
  deal: {
    singular: "deal",
    plural: "deals",
    empty: "Create a deal when a prospect has a real opportunity attached.",
    columns: [
      column<Deal>("company_name", "Company", (r) => r.company_name),
      column<Deal>("stage_name", "Stage", (r) => <StatusBadge value={r.stage_name} tone={r.stage_kind} />),
      column<Deal>("value_minor", "Value", (r) => money(r.value_minor, r.currency), { align: "right" }),
      column<Deal>("probability", "Probability", (r) => `${r.probability}%`, { align: "right" }),
      column<Deal>("expected_close_date", "Expected close", (r) =>
        r.stage_kind === "open" ? <DueDate value={r.expected_close_date} /> : r.expected_close_date && date(r.expected_close_date),
      ),
      column<Deal>("owner", "Owner", (r) => r.owner),
      tags,
      created,
      updated,
    ],
    form: [
      { key: "name", label: "Deal name", type: "text", required: true, wide: true },
      { key: "company", label: "Company", type: "company" },
      { key: "stage_id", label: "Stage", type: "stage", required: true },
      { key: "value", label: "Estimated value", type: "money" },
      { key: "currency", label: "Currency", type: "text", required: true },
      { key: "probability", label: "Probability (%)", type: "number" },
      { key: "expected_close_date", label: "Expected close", type: "date" },
      { key: "owner", label: "Owner", type: "text" },
      { key: "contacts", label: "Contacts", type: "contacts", wide: true },
    ],
  },
};

export function DueDate({ value }: { value: string | null }) {
  if (!value) return null;
  return <span className={isOverdue(value) ? "text-destructive" : undefined}>{date(value)}</span>;
}
