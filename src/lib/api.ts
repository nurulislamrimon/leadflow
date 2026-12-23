import { Channel, invoke } from "@tauri-apps/api/core";

export type Entity = "company" | "contact" | "lead" | "deal";

export interface Settings {
  theme: "light" | "dark" | "system";
  workspace_name: string;
  owner_name: string;
  default_currency: string;
}

export interface Named {
  id: string;
  name: string;
}

interface Base extends Named {
  tags: string[];
  created_at: string;
  updated_at: string;
}

export interface Company extends Base {
  website: string | null;
  industry: string | null;
  size: string | null;
  location: string | null;
  description: string | null;
  opportunities: string | null;
  linkedin_url: string | null;
  x_url: string | null;
  facebook_url: string | null;
  contact_count: number;
}

export interface Contact extends Base {
  email: string | null;
  phone: string | null;
  job_title: string | null;
  company_id: string | null;
  company_name: string | null;
  linkedin_url: string | null;
  website: string | null;
  location: string | null;
  source: string | null;
  status: string;
}

export interface Lead extends Base {
  contact_id: string | null;
  contact_name: string | null;
  company_id: string | null;
  company_name: string | null;
  source: string | null;
  pipeline_id: string | null;
  status: string;
  score: number | null;
  priority: string;
  research: string | null;
  last_interaction_at: string | null;
  next_follow_up_at: string | null;
}

export interface Deal extends Base {
  company_id: string | null;
  company_name: string | null;
  lead_id: string | null;
  stage_id: string;
  stage_name: string;
  stage_kind: "open" | "won" | "lost";
  value_minor: number;
  currency: string;
  probability: number;
  expected_close_date: string | null;
  owner: string | null;
  closed_at: string | null;
  contacts: Named[];
}

export interface RecordTypes {
  company: Company;
  contact: Contact;
  lead: Lead;
  deal: Deal;
}
export type AnyRecord = RecordTypes[Entity];

export interface ListQuery {
  search?: string;
  status?: string | null;
  priority?: string | null;
  stage_id?: string | null;
  company_id?: string | null;
  source_id?: string | null;
  tag_id?: string | null;
  duplicates?: boolean;
  ids?: string[];
  sort?: string | null;
  desc?: boolean;
  limit?: number;
  offset?: number;
}

export interface Page<T> {
  items: T[];
  total: number;
}

export interface Stage extends Named {
  pipeline_id: string;
  kind: "open" | "won" | "lost";
  probability: number;
}
export interface StageInput extends Omit<Stage, "id" | "pipeline_id"> {
  id: string | null;
}
export interface StageTotal {
  stage_id: string;
  currency: string;
  count: number;
  value_minor: number;
}

export type FieldKind = "text" | "number" | "date" | "url";
export interface CustomField extends Named {
  entity: Entity;
  kind: FieldKind;
}
export interface Lookups {
  sources: Named[];
  tags: Named[];
  custom_fields: CustomField[];
}
export interface Segment extends Named {
  filter: string;
}

export type ActivityKind = "note" | "call" | "email" | "meeting" | "task" | "system";
export interface Activity {
  id: string;
  kind: ActivityKind;
  body: string;
  entity: Entity;
  record_id: string;
  record_name: string;
  due_at: string | null;
  completed_at: string | null;
  created_at: string;
}
export interface Attachment {
  id: string;
  file_name: string;
  size_bytes: number;
  created_at: string;
}

export interface Overview {
  counts: Record<
    "leads" | "qualified_leads" | "companies" | "contacts" | "open_deals" | "won_deals" | "lost_deals",
    number
  >;
  pipeline: { currency: string; value_minor: number }[];
  follow_ups: { id: string; name: string; next_follow_up_at: string }[];
  tasks: Activity[];
  recent: Activity[];
}
export interface Hit extends Named {
  entity: Entity;
  detail: string | null;
}

export interface CsvPreview {
  headers: string[];
  rows: string[][];
  fields: string[];
  mapping: (string | null)[];
}
export interface CsvReport {
  created: number;
  duplicates: number;
  failed: number;
  errors: string[];
}

export type BulkChange =
  | { type: "status" | "priority" | "stage" | "add_tag"; value: string }
  | { type: "delete" };

export type ProviderKind = "openai" | "anthropic" | "gemini" | "deepseek" | "openrouter" | "ollama" | "compatible";

export interface Provider extends Named {
  kind: ProviderKind;
  base_url: string;
  has_key: boolean;
  timeout_secs: number;
  enabled: boolean;
  last_checked_at: string | null;
  last_error: string | null;
}

export interface ProviderInput {
  name: string;
  kind: ProviderKind;
  base_url: string | null;
  /** Null keeps the stored key, empty text removes it. */
  api_key: string | null;
  timeout_secs: number;
  enabled: boolean;
}

/** Prices are millionths of a US dollar per million tokens. Null means unknown. */
interface ModelFacts {
  context_window: number | null;
  max_output_tokens: number | null;
  input_price: number | null;
  cached_input_price: number | null;
  output_price: number | null;
}

/** A model on offer from a provider. Null means the provider does not say. */
export interface RemoteModel extends ModelFacts {
  model: string;
  name: string;
  supports_tools: boolean | null;
  supports_structured: boolean | null;
  supports_temperature: boolean | null;
}

export interface ModelInput extends ModelFacts {
  provider_id: string;
  model: string;
  name: string;
  supports_tools: boolean;
  supports_structured: boolean;
  supports_streaming: boolean;
  supports_temperature: boolean;
  fallback_model_id: string | null;
}

export interface Model extends ModelInput {
  id: string;
  provider_name: string;
  is_default: boolean;
}

export type ChatEvent =
  | { type: "text"; text: string }
  | { type: "retrying"; reason: string; delay_secs: number }
  | { type: "switched"; from: string; to: string; reason: string };

export interface Answer {
  model_name: string;
  stop: "finished" | "tool_use" | "max_tokens" | "refused" | "other";
  usage: { input_tokens: number; output_tokens: number };
}

export interface UsageSummary {
  provider_name: string;
  model: string;
  requests: number;
  failed: number;
  input_tokens: number;
  output_tokens: number;
  cost_micros: number;
  unpriced: number;
}

export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
      throw new ApiError(String(error.code), String(error.message));
    }
    throw new ApiError("internal", typeof error === "string" ? error : "Something went wrong. Check the log file.");
  }
}

export const api = {
  appInfo: () => call<{ version: string; startup_error: string | null }>("app_info"),
  settings: () => call<Settings>("settings_get"),
  updateSettings: (input: Settings) => call<Settings>("settings_update", { input }),

  list: <E extends Entity>(entity: E, query: ListQuery) =>
    call<Page<RecordTypes[E]>>("records_list", { entity, query }),
  get: <E extends Entity>(entity: E, id: string) => call<RecordTypes[E]>("record_get", { entity, id }),
  save: (entity: Entity, id: string | null, input: Record<string, unknown>) =>
    call<string>("record_save", { entity, id, input }),
  customValues: (id: string) => call<Record<string, string>>("record_custom_values", { id }),
  bulk: (entity: Entity, ids: string[], change: BulkChange) => call<number>("records_bulk", { entity, ids, change }),

  stages: () => call<Stage[]>("stages_list"),
  saveStages: (stages: StageInput[]) => call<Stage[]>("stages_save", { stages }),
  stageTotals: () => call<StageTotal[]>("stage_totals"),

  lookups: () => call<Lookups>("lookups_get"),
  createCustomField: (entity: Entity, name: string, kind: FieldKind) =>
    call<null>("custom_field_create", { entity, name, kind }),
  deleteCustomField: (id: string) => call<null>("custom_field_delete", { id }),
  segments: (entity: Entity) => call<Segment[]>("segments_list", { entity }),
  saveSegment: (entity: Entity, name: string, filter: string) => call<null>("segment_save", { entity, name, filter }),
  deleteSegment: (id: string) => call<null>("segment_delete", { id }),

  timeline: (entity: Entity, id: string) => call<Activity[]>("activity_timeline", { entity, id }),
  recentActivity: () => call<Activity[]>("activity_recent"),
  openTasks: () => call<Activity[]>("tasks_open"),
  addActivity: (input: {
    entity: Entity;
    record_id: string;
    kind: ActivityKind;
    body: string;
    due_at: string | null;
  }) => call<null>("activity_add", { input }),
  deleteActivity: (id: string) => call<null>("activity_delete", { id }),
  setTaskDone: (id: string, done: boolean) => call<null>("task_set_done", { id, done }),

  attachments: (entity: Entity, id: string) => call<Attachment[]>("attachments_list", { entity, id }),
  addAttachment: (entity: Entity, id: string) => call<boolean>("attachment_add", { entity, id }),
  saveAttachmentAs: (id: string) => call<boolean>("attachment_save_as", { id }),
  deleteAttachment: (id: string) => call<null>("attachment_delete", { id }),

  pickCsv: (entity: Entity) => call<CsvPreview | null>("csv_pick", { entity }),
  importCsv: (entity: Entity, mapping: (string | null)[], createLeads: boolean) =>
    call<CsvReport>("csv_import", { entity, mapping, createLeads }),
  exportCsv: (entity: Entity, query: ListQuery) => call<number | null>("csv_export", { entity, query }),

  overview: () => call<Overview>("overview_get"),
  search: (term: string) => call<Hit[]>("search", { term }),

  providers: () => call<Provider[]>("providers_list"),
  saveProvider: (id: string | null, input: ProviderInput) => call<string>("provider_save", { id, input }),
  deleteProvider: (id: string) => call<null>("provider_delete", { id }),
  testProvider: (id: string) => call<RemoteModel[]>("provider_test", { id }),
  models: () => call<Model[]>("models_list"),
  saveModel: (id: string | null, input: ModelInput) => call<string>("model_save", { id, input }),
  deleteModel: (id: string) => call<null>("model_delete", { id }),
  setDefaultModel: (id: string) => call<null>("model_set_default", { id }),
  tryModel: (requestId: string, modelId: string, prompt: string, onEvent: (event: ChatEvent) => void) =>
    call<Answer>("model_try", { requestId, modelId, prompt, onEvent: new Channel<ChatEvent>(onEvent) }),
  cancelAi: (requestId: string) => call<null>("ai_cancel", { requestId }),
  aiUsage: (days: number) => call<UsageSummary[]>("ai_usage", { days }),
};
