import { describe, expect, it } from "vitest";
import { label, minorToText, textToMinor } from "@/lib/format";
import { toInput } from "@/lib/record-form";
import type { Lead } from "@/lib/api";

describe("money", () => {
  it("converts without floating point errors", () => {
    expect(textToMinor("1,234.56", "USD")).toBe(123456);
    expect(textToMinor("0.29", "USD")).toBe(29);
    expect(textToMinor("1.1", "USD")).toBe(110);
    expect(textToMinor("500", "JPY")).toBe(500);
    expect(minorToText(123456, "USD")).toBe("1234.56");
  });
  it("rejects what is not an amount in that currency", () => {
    for (const bad of ["", "abc", "-5", "1.234", "1e5", "99999999999999999"]) expect(textToMinor(bad, "USD")).toBeNull();
    expect(textToMinor("5.5", "JPY")).toBeNull();
  });
});

it("labels keys", () => expect(label("do_not_contact")).toBe("Do not contact"));

it("keeps values the form does not show when saving", () => {
  const lead = { id: "1", name: "A", pipeline_id: "default", tags: ["x"] } as Lead;
  const input = toInput("lead", lead, { fields: { name: "B", score: "" }, links: {}, tags: "x, y", custom: {} });
  expect(input).toMatchObject({ name: "B", pipeline_id: "default", score: null, company_id: null, tags: ["x", "y"] });
});
