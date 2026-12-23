import { z } from "zod";
import type { Model, ModelInput, ProviderKind, RemoteModel } from "@/lib/api";
import { microsToText, textToMicros } from "@/lib/format";

export const providerKinds: Record<ProviderKind, { label: string; url: string; needsKey: boolean }> = {
  openai: { label: "OpenAI", url: "https://api.openai.com/v1", needsKey: true },
  anthropic: { label: "Anthropic", url: "https://api.anthropic.com/v1", needsKey: true },
  gemini: { label: "Google Gemini", url: "https://generativelanguage.googleapis.com/v1beta", needsKey: true },
  deepseek: { label: "DeepSeek", url: "https://api.deepseek.com", needsKey: true },
  openrouter: { label: "OpenRouter", url: "https://openrouter.ai/api/v1", needsKey: true },
  ollama: { label: "Ollama", url: "http://localhost:11434/v1", needsKey: false },
  compatible: { label: "OpenAI-compatible server", url: "", needsKey: false },
};

const price = z.string().refine((v) => !v.trim() || textToMicros(v) !== null, "Enter an amount in dollars.");
const count = z.string().refine((v) => !v.trim() || /^[1-9]\d{0,8}$/.test(v.trim()), "Enter a whole number.");

export const modelSchema = z.object({
  model: z.string().trim().min(1, "Model ID is required."),
  name: z.string(),
  supports_tools: z.boolean(),
  supports_structured: z.boolean(),
  supports_streaming: z.boolean(),
  supports_temperature: z.boolean(),
  context_window: count,
  max_output_tokens: count,
  input_price: price,
  cached_input_price: price,
  output_price: price,
  fallback_model_id: z.string().nullable(),
});
export type ModelForm = z.infer<typeof modelSchema>;

const number = (value: number | null) => (value === null ? "" : String(value));
const money = (value: number | null) => (value === null ? "" : microsToText(value));

/** What a provider reports about a model, with a safe assumption for what it leaves out. */
export function modelForm(source: Model | RemoteModel): ModelForm {
  return {
    model: source.model,
    name: source.name,
    supports_tools: source.supports_tools ?? true,
    // Without it the schema goes into the prompt, which works with every model.
    supports_structured: source.supports_structured ?? false,
    supports_streaming: "supports_streaming" in source ? source.supports_streaming : true,
    supports_temperature: source.supports_temperature ?? true,
    context_window: number(source.context_window),
    max_output_tokens: number(source.max_output_tokens),
    input_price: money(source.input_price),
    cached_input_price: money(source.cached_input_price),
    output_price: money(source.output_price),
    fallback_model_id: "fallback_model_id" in source ? source.fallback_model_id : null,
  };
}

export const blankModel: RemoteModel = {
  model: "", name: "", supports_tools: null, supports_structured: null, supports_temperature: null,
  context_window: null, max_output_tokens: null, input_price: null, cached_input_price: null, output_price: null,
};

export function modelInput(providerId: string, form: ModelForm): ModelInput {
  const whole = (text: string) => (text.trim() ? Number(text) : null);
  return {
    ...form,
    provider_id: providerId,
    context_window: whole(form.context_window),
    max_output_tokens: whole(form.max_output_tokens),
    input_price: textToMicros(form.input_price),
    cached_input_price: textToMicros(form.cached_input_price),
    output_price: textToMicros(form.output_price),
  };
}
