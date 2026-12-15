export type Cell = string | number | null;

// Names of tokens and validators are whatever their owners wrote. A spreadsheet runs a cell that starts
// with one of these as a formula, so such a text gets an apostrophe in front. Numbers stay numbers.
const FORMULA = /^[=+\-@\t\r]/;

function field(c: Cell): string {
  const s = typeof c === "string" && FORMULA.test(c) ? `'${c}` : String(c ?? "");
  return /[",\r\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
}

/// The rows as CSV (RFC 4180) under a header row.
export const toCsv = (head: readonly string[], rows: readonly (readonly Cell[])[]): string => [head, ...rows].map((r) => `${r.map(field).join(",")}\r\n`).join("");
