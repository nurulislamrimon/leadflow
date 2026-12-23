function fractionDigits(currency: string): number {
  return new Intl.NumberFormat("en", { style: "currency", currency }).resolvedOptions().maximumFractionDigits ?? 2;
}

/** Formats an amount held in minor units, e.g. 123456 USD -> $1,234.56. */
export function money(minor: number, currency: string, compact = false): string {
  return new Intl.NumberFormat(undefined, {
    style: "currency",
    currency,
    ...(compact ? { notation: "compact", maximumFractionDigits: 1 } : {}),
  }).format(minor / 10 ** fractionDigits(currency));
}

/** Minor units as plain editable text, e.g. 123456 USD -> "1234.56". */
export function minorToText(minor: number, currency: string): string {
  return (minor / 10 ** fractionDigits(currency)).toFixed(fractionDigits(currency));
}

/** Parses typed text to minor units without floating point. Returns null if it is not an amount. */
export function textToMinor(text: string, currency: string): number | null {
  return scaled(text, fractionDigits(currency));
}

/** Dollars as typed to millionths of a dollar. Returns null if it is not an amount. */
export const textToMicros = (text: string) => scaled(text, 6);

/** Millionths of a dollar as plain editable text, e.g. 2500000 -> "2.5". */
export const microsToText = (micros: number) => String(micros / 1e6);

/** AI costs are often far below a cent, so small amounts keep more digits. */
export function usd(micros: number): string {
  const dollars = micros / 1e6;
  return new Intl.NumberFormat(undefined, {
    style: "currency",
    currency: "USD",
    maximumFractionDigits: dollars > 0 && dollars < 1 ? 4 : 2,
  }).format(dollars);
}

function scaled(text: string, digits: number): number | null {
  const match = /^(\d+)(?:\.(\d*))?$/.exec(text.replace(/[,\s]/g, ""));
  if (!match) return null;
  const fraction = match[2] ?? "";
  if (fraction.length > digits) return null;
  const minor = Number(`${match[1]}${fraction.padEnd(digits, "0")}`);
  return Number.isSafeInteger(minor) ? minor : null;
}

export function isCurrency(code: string): boolean {
  return Intl.supportedValuesOf("currency").includes(code.toUpperCase());
}

/** Accepts a calendar date or a UTC timestamp. A calendar date is never shifted by time zone. */
export function date(value: string): string {
  const parsed = new Date(value.length === 10 ? `${value}T00:00:00` : value);
  return parsed.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}

export function dateTime(value: string): string {
  return new Date(value).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** Today's calendar date where the user is, as YYYY-MM-DD. */
export function today(): string {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

export const isOverdue = (value: string) => value.slice(0, 10) < today();

/** "do_not_contact" -> "Do not contact" */
export function label(key: string): string {
  const text = key.replaceAll("_", " ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function fileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  return bytes < 1024 ** 2 ? `${(bytes / 1024).toFixed(0)} KB` : `${(bytes / 1024 ** 2).toFixed(1)} MB`;
}
