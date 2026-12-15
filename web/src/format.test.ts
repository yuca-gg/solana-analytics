import { describe, expect, it } from "vitest";
import { dateTimeSec, dayTime, dexName, exact, floorTxt, leak, money, pct, sameNameText, span, units } from "./format";

describe("format", () => {
  it("compacts money from $1,000 and keeps cents below $100", () => {
    expect(money(25091.92)).toBe("$25.1K");
    expect(money(2454.41)).toBe("$2.45K");
    expect(money(642427717.64)).toBe("$642M");
    expect(money(999999)).toBe("$1.00M");
    expect(money(4641279224.99)).toBe("$4.64B");
    expect(money(351.19)).toBe("$351");
    expect(money(5.76)).toBe("$5.76");
    expect(exact(1234.5)).toBe("$1,234.50");
  });
  it("gives leakage two significant digits under $1", () => {
    expect(leak(0)).toBe("$0");
    expect(leak(0.00004)).toBe("<$0.0001");
    expect(leak(0.0011223)).toBe("$0.0011");
    expect(leak(1.234)).toBe("$1.23");
    expect(leak(17.9685)).toBe("$18.0");
  });
  it("writes atomic amounts exactly", () => {
    expect(units("45152", 9)).toBe("0.000045152");
    expect(units("10300349", 6)).toBe("10.300349");
    expect(units("18446744073709551615000", 9)).toBe("18,446,744,073,709.551615");
    expect(units("5000000000", 9)).toBe("5");
  });

  it("never shows a small share as 0%", () => {
    expect(pct(0.001)).toBe("<1%");
    expect(pct(0.256)).toBe("26%");
  });
  it("names durations and floors", () => {
    expect(span(647817)).toBe("7 days 11 hours");
    expect(span(2651)).toBe("44 minutes");
    expect(span(3600)).toBe("1 hour 0 minutes");
    expect(floorTxt(417)).toBe("$417");
    expect(floorTxt(300000)).toBe("$300K");
  });
  it("names DEXes and marks a shared name", () => {
    expect([dexName("pumpswap"), dexName("raydium-cpmm"), dexName("new-dex"), dexName("")]).toEqual(["PumpSwap", "Raydium CPMM", "new-dex", "Not recorded"]);
    expect([sameNameText(1), sameNameText(1200), sameNameText(null)]).toEqual([
      "Name is on CoinGecko, mint is not · 1 holder",
      "Name is on CoinGecko, mint is not · 1,200 holders",
      "Name is on CoinGecko, mint is not",
    ]);
  });
  it("writes times in UTC", () => {
    expect(dayTime("2026-12-08T18:22:56Z")).toBe("8 Dec, 18:22");
    expect(dateTimeSec("2026-12-08T18:22:56Z")).toBe("8 Dec 2026, 18:22:56");
  });
});
