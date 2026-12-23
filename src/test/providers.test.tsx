import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { App } from "@/app";

const provider = {
  id: "p1", name: "OpenRouter", kind: "openrouter", base_url: "https://openrouter.ai/api/v1", has_key: true,
  timeout_secs: 120, enabled: true, last_checked_at: null as string | null, last_error: null as string | null,
};
const remote = {
  model: "a/b", name: "Model B", supports_tools: true, supports_structured: null, supports_temperature: false,
  context_window: 1000, max_output_tokens: null, input_price: 4_000_000, cached_input_price: null, output_price: 20_000_000,
};
const model = {
  ...remote, id: "m1", provider_id: "p1", provider_name: "OpenRouter", supports_structured: false, supports_streaming: true,
  fallback_model_id: null, is_default: true,
};

type Handler = (args: Record<string, unknown>) => unknown;
let handlers: Record<string, Handler>;
const ipc = vi.fn();
const calls = (command: string) => ipc.mock.calls.filter((c) => c[0] === command).map((c) => c[1]);

beforeEach(() => {
  ipc.mockReset();
  handlers = {
    app_info: () => ({ version: "0.1.0", startup_error: null }),
    settings_get: () => ({ theme: "light", workspace_name: "Test", owner_name: "Me", default_currency: "USD" }),
    providers_list: () => [provider],
    models_list: () => [model],
    ai_usage: () => [],
    provider_save: () => "p1",
    provider_test: () => [remote],
    model_save: () => "m1",
    ai_cancel: () => null,
  };
  mockIPC((command, args) => {
    ipc(command, args);
    const handler = handlers[command];
    if (!handler) throw { code: "missing", message: `No handler for ${command}` };
    return handler((args ?? {}) as Record<string, unknown>);
  });
});

it("adds a provider and checks the connection", async () => {
  handlers.providers_list = () => [];
  render(<App initialPath="/providers" />);
  await screen.findByText("No AI provider connected");
  await userEvent.click(screen.getAllByRole("button", { name: "Add provider" })[1] as HTMLElement);
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(within(dialog).getByLabelText("API key"), "sk-test");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(calls("provider_test")).toEqual([{ id: "p1" }]));
  expect(calls("provider_save")[0]).toMatchObject({
    id: null, input: { kind: "openai", name: "OpenAI", base_url: "https://api.openai.com/v1", api_key: "sk-test" },
  });
});

it("keeps the saved key unless it is changed or removed", async () => {
  render(<App initialPath="/providers" />);
  const edit = async () => {
    await userEvent.click(await screen.findByRole("button", { name: "More actions for OpenRouter" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Edit" }));
    return screen.findByRole("dialog");
  };
  await userEvent.click(within(await edit()).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(calls("provider_save")[0]).toMatchObject({ id: "p1", input: { api_key: null } }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  const dialog = await edit();
  await userEvent.click(within(dialog).getByLabelText("Remove the saved key"));
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(calls("provider_save")[1]).toMatchObject({ input: { api_key: "" } }));
});

it("shows a rejected key next to the provider", async () => {
  let error: string | null = null;
  handlers.providers_list = () => [{ ...provider, last_error: error }];
  handlers.provider_test = () => {
    error = "The API key was rejected.";
    throw { code: "ai_auth", message: error };
  };
  render(<App initialPath="/providers" />);
  await userEvent.click(await screen.findByRole("button", { name: "Test connection" }));
  expect(await within(screen.getByRole("region", { name: "OpenRouter" })).findByText("The API key was rejected.")).toBeInTheDocument();
});

it("fills in a model from what the provider reports", async () => {
  render(<App initialPath="/providers" />);
  await userEvent.click(await screen.findByRole("button", { name: "Add model" }));
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findByText(/1 models on offer/);
  await userEvent.type(within(dialog).getByLabelText("Model ID"), "a/b");
  expect(within(dialog).getByLabelText("Input price")).toHaveValue("4");
  await userEvent.type(within(dialog).getByLabelText("Cached input price"), "0.25");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(calls("model_save")).toHaveLength(1));
  expect(calls("model_save")[0]).toMatchObject({
    id: null,
    input: {
      provider_id: "p1", model: "a/b", name: "Model B", supports_tools: true, supports_structured: false, supports_temperature: false,
      input_price: 4_000_000, cached_input_price: 250_000, output_price: 20_000_000, context_window: 1000, max_output_tokens: null,
    },
  });
});

it("stops a running request and says so", async () => {
  let fail: (error: unknown) => void = () => {};
  handlers.model_try = () => new Promise((_, reject) => { fail = reject; });
  handlers.ai_cancel = () => fail({ code: "ai_cancelled", message: "Stopped." });
  render(<App initialPath="/providers" />);
  await userEvent.click(await screen.findByRole("button", { name: "Try" }));
  await userEvent.click(await screen.findByRole("button", { name: "Send" }));
  await userEvent.click(await screen.findByRole("button", { name: "Stop" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Stopped.");
  const [sent] = calls("model_try") as { requestId: string }[];
  expect(calls("ai_cancel")).toEqual([{ requestId: sent?.requestId }]);
});
