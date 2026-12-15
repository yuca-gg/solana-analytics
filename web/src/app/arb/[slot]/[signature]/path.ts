import type { Schemas } from "@/lib/atlasApi";

type Swap = Schemas["ArbDetailResponse"]["arb"]["swaps"][number];

/// What the swaps left in each token that did not come out even: got less given, in atomic units.
export function left(swaps: readonly Swap[]): [mint: string, atomic: bigint][] {
  const by = new Map<string, bigint>();
  const add = (mint: string, v: bigint) => by.set(mint, (by.get(mint) ?? BigInt(0)) + v);
  for (const s of swaps) {
    add(s.mint_in, -BigInt(s.amount_in));
    add(s.mint_out, BigInt(s.amount_out));
  }
  return [...by].filter(([, v]) => v !== BigInt(0));
}

/// Whether each swap spends the token the one before it got, and the last gets the one first spent.
export const isLoop = (swaps: readonly Swap[]): boolean => swaps.every((s, i) => s.mint_in === swaps.at(i - 1)!.mint_out);
