import { expect, it } from "vitest";
import { toCsv } from "./csv";

it("writes a header, then one line per row, numbers in full", () => {
  expect(toCsv(["mint", "arb_value_usd"], [["abc", 1234.56789012], ["def", -0.1], ["ghi", null]])).toBe("mint,arb_value_usd\r\nabc,1234.56789012\r\ndef,-0.1\r\nghi,\r\n");
});

it("quotes commas, quotes and line breaks", () => {
  expect(toCsv(["name"], [["a,b"], ['say "hi"'], ["two\nlines"]])).toBe('name\r\n"a,b"\r\n"say ""hi"""\r\n"two\nlines"\r\n');
});

it("keeps a spreadsheet from running text as a formula", () => {
  for (const c of ["=", "+", "-", "@", "\t"]) expect(toCsv(["n"], [[`${c}1`]])).toBe(`n\r\n'${c}1\r\n`);
  expect(toCsv(["n"], [["\r=1"]])).toBe(`n\r\n"'\r=1"\r\n`);
  expect(toCsv(["n"], [['=HYPERLINK("x","y")']])).toBe(`n\r\n"'=HYPERLINK(""x"",""y"")"\r\n`);
});
