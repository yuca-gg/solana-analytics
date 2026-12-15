import { expect, it, vi } from "vitest";

vi.mock("server-only", () => ({}));
const { infoOf, poolInfos } = await import("./coingecko");

it("names pools, and leaves out liquidity CoinGecko does not know", () => {
  const pools = poolInfos([
    { data: [{ attributes: { address: "a", name: "AAA / SOL ", reserve_in_usd: "12.5" } }] },
    { data: [{ attributes: { address: "b", name: "BBB / SOL", reserve_in_usd: null } }, { attributes: { address: "c", name: null, reserve_in_usd: "1" } }] },
    {},
  ]);
  expect([...pools]).toEqual([
    ["a", { name: "AAA / SOL", reserve: 12.5 }],
    ["b", { name: "BBB / SOL", reserve: null }],
  ]);
});

it("reads a token's info, with nulls for what is missing", () => {
  const attributes = { holders: { count: 918, distribution_percentage: { top_10: "84.9792" } }, launchpad_details: { completed_at: "2026-12-05T02:20:31.000Z" } };
  expect(infoOf({ data: { attributes } })).toEqual({ holders: 918, top10: 84.9792, graduatedAt: "2026-12-05T02:20:31.000Z" });
  const none = { holders: null, top10: null, graduatedAt: null };
  expect(infoOf({ data: { attributes: { holders: { count: null, distribution_percentage: null }, launchpad_details: null } } })).toEqual(none);
  expect(infoOf({ errors: [{ status: "404" }] })).toEqual(none);
  expect(infoOf(null)).toEqual(none);
});
