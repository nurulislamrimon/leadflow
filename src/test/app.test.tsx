import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { App } from "@/app";

const contact = {
  id: "c1", name: "Ann Lee", email: "ann@acme.com", phone: null, job_title: "CEO", company_id: null, company_name: null,
  linkedin_url: null, website: null, location: null, source: null, status: "active", tags: [],
  created_at: "2026-01-02T10:00:00.000Z", updated_at: "2026-01-02T10:00:00.000Z",
};
const stage = (id: string, name: string, kind = "open") => ({ id, name, kind, pipeline_id: "default", probability: 10 });
const deal = {
  id: "d1", name: "New site", company_id: null, company_name: "Acme", lead_id: null, stage_id: "new", stage_name: "New",
  stage_kind: "open", value_minor: 123456, currency: "USD", probability: 10, expected_close_date: null, owner: null,
  closed_at: null, contacts: [], tags: [], created_at: contact.created_at, updated_at: contact.updated_at,
};

type Handler = (args: Record<string, unknown>) => unknown;
let handlers: Record<string, Handler>;
const ipc = vi.fn();

beforeEach(() => {
  ipc.mockReset();
  handlers = {
    app_info: () => ({ version: "0.1.0", startup_error: null }),
    settings_get: () => ({ theme: "light", workspace_name: "Test", owner_name: "Me", default_currency: "USD" }),
    lookups_get: () => ({ sources: [], tags: [], custom_fields: [] }),
    stages_list: () => [stage("new", "New"), stage("won", "Won", "won")],
    stage_totals: () => [],
    segments_list: () => [],
    record_custom_values: () => ({}),
    activity_timeline: () => [],
    attachments_list: () => [],
    records_list: () => ({ items: [contact], total: 1 }),
    record_get: () => contact,
    record_save: () => "c1",
    records_bulk: () => 1,
  };
  mockIPC((command, args) => {
    ipc(command, args);
    const handler = handlers[command];
    if (!handler) throw { code: "missing", message: `No handler for ${command}` };
    return handler((args ?? {}) as Record<string, unknown>);
  });
});

const calls = (command: string) => ipc.mock.calls.filter((c) => c[0] === command).map((c) => c[1]);

it("shows why the database could not be opened", async () => {
  handlers.app_info = () => ({ version: "0.1.0", startup_error: "Newer database" });
  render(<App />);
  expect(await screen.findByText("Newer database")).toBeInTheDocument();
});

it("navigates, and says which modules are not available", async () => {
  render(<App initialPath="/contacts" />);
  await userEvent.click(await screen.findByRole("link", { name: "AI Agents" }));
  expect(await screen.findByText("Not available in this version")).toBeInTheDocument();
});

it("shows a failed query with a retry", async () => {
  handlers.records_list = () => { throw { code: "database", message: "Disk problem" }; };
  render(<App initialPath="/contacts" />);
  expect(await screen.findByText("Disk problem")).toBeInTheDocument();
  handlers.records_list = () => ({ items: [contact], total: 1 });
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByText("Ann Lee")).toBeInTheDocument();
});

it("validates and creates a contact", async () => {
  render(<App initialPath="/contacts" />);
  await userEvent.click(await screen.findByRole("button", { name: "New contact" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(await within(dialog).findByLabelText("Email"), "nope");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  expect(await within(dialog).findByText("Name is required.")).toBeInTheDocument();
  expect(within(dialog).getByText("Enter a valid email address.")).toBeInTheDocument();
  expect(calls("record_save")).toHaveLength(0);

  await userEvent.type(within(dialog).getByLabelText("Name"), "Ann Lee");
  await userEvent.clear(within(dialog).getByLabelText("Email"));
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(calls("record_save")).toHaveLength(1));
  expect(calls("record_save")[0]).toMatchObject({ entity: "contact", id: null, input: { name: "Ann Lee", email: null, status: "active" } });
});

it("filters on the server and sorts by column", async () => {
  render(<App initialPath="/contacts" />);
  await userEvent.type(await screen.findByLabelText("Search contacts"), "ann");
  await waitFor(() => expect(calls("records_list").at(-1)).toMatchObject({ query: { search: "ann" } }));
  await userEvent.click(screen.getByRole("button", { name: "Name" }));
  await waitFor(() => expect(calls("records_list").at(-1)).toMatchObject({ query: { sort: "name", desc: false } }));
});

it("asks before deleting selected records", async () => {
  render(<App initialPath="/contacts" />);
  await userEvent.click(await screen.findByLabelText("Select Ann Lee"));
  await userEvent.click(within(screen.getByRole("toolbar")).getByRole("button", { name: "Delete" }));
  expect(calls("records_bulk")).toHaveLength(0);
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(calls("records_bulk")[0]).toEqual({ entity: "contact", ids: ["c1"], change: { type: "delete" } }));
});

it("moves a deal between stages from the board", async () => {
  handlers.records_list = (args) =>
    (args.query as { stage_id: string }).stage_id === "new" ? { items: [deal], total: 1 } : { items: [], total: 0 };
  render(<App initialPath="/deals" />);
  await userEvent.pointer({ keys: "[MouseRight]", target: await screen.findByText("New site") });
  await userEvent.click(await screen.findByRole("menuitem", { name: "Move to Won" }));
  await waitFor(() => expect(calls("records_bulk")[0]).toEqual({ entity: "deal", ids: ["d1"], change: { type: "stage", value: "won" } }));
});

it("opens a search result from the command menu", async () => {
  handlers.search = () => [{ entity: "contact", id: "c1", name: "Ann Lee", detail: null }];
  render(<App initialPath="/crm" />);
  await screen.findByRole("heading", { name: "CRM" });
  await userEvent.keyboard("{Control>}k{/Control}");
  await userEvent.type(await screen.findByPlaceholderText(/Search records/), "ann");
  await userEvent.click(await screen.findByText("Ann Lee"));
  expect(await screen.findByRole("heading", { name: "Ann Lee" })).toBeInTheDocument();
});
