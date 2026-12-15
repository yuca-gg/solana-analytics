import { expect, it } from "vitest";
import { isLoop, left } from "./path";

const swap = (mint_in: string, amount_in: string, mint_out: string, amount_out: string) => ({ dex: "d", pool: null, mint_in, mint_out, amount_in, amount_out });

it("adds up what the swaps left, by token", () => {
  // Two pools sold into, beyond what a double holds; a little of the token is left over.
  const swaps = [swap("SOL", "9007199254740993", "TOK", "100"), swap("TOK", "60", "SOL", "9007199254740993"), swap("TOK", "39", "SOL", "7")];
  expect(left(swaps)).toEqual([
    ["SOL", BigInt(7)],
    ["TOK", BigInt(1)],
  ]);
  expect(left([swap("A", "5", "B", "3"), swap("B", "3", "A", "5")])).toEqual([]);
});

it("tells a loop of swaps from any other set", () => {
  expect(isLoop([swap("A", "1", "B", "1"), swap("B", "1", "C", "1"), swap("C", "1", "A", "2")])).toBe(true);
  expect(isLoop([swap("A", "1", "B", "1"), swap("A", "1", "B", "1"), swap("B", "2", "A", "3")])).toBe(false);
  expect(isLoop([swap("A", "1", "B", "1"), swap("B", "1", "C", "1")])).toBe(false);
});
