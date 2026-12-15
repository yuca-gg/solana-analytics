import { expect, it } from "vitest";
import type { Validator } from "./calc";
import { byRegion, bySlots, holdingHalf } from "./calc";

const v = (identity: string, leader_slots: number, arb_value_usd: number, country_code: string | null = null, country: string | null = null): Validator => ({
  identity, vote_account: null, name: null, client: "Agave", country, country_code, city: null, stake_sol: null,
  leader_slots, arb_count: 1, arb_value_usd, arb_value_share: 0, backrun_value_usd: 0, arb_value_per_1k_slots_usd: 0, jito_tips_usd: 0,
});

it("sets the slots of the busiest leaders against their arb value", () => {
  const all = Array.from({ length: 60 }, (_, i) => v(String(i), i < 10 ? 50 : 10, i < 10 ? 10 : 2));
  expect(bySlots(all.reverse())).toEqual([
    { label: "Top 10", leaders: 10, slots: 0.5, value: 0.5 },
    { label: "11 to 50", leaders: 40, slots: 0.4, value: 0.4 },
    { label: "51 to 60", leaders: 10, slots: 0.1, value: 0.1 },
  ]);
  expect(bySlots([])).toEqual([]);
});

it("counts the leaders whose blocks held half of the value", () => {
  expect(holdingHalf([v("a", 1, 1), v("b", 1, 6), v("c", 1, 3), v("d", 1, 2)])).toBe(1);
  expect(holdingHalf([v("a", 1, 3), v("b", 1, 3), v("c", 1, 3), v("d", 1, 3)])).toBe(2);
  expect(holdingHalf([v("a", 1, 0)])).toBe(0);
});

it("adds leaders up by region, a suburb with its hub, the small ones and the unplaced last", () => {
  const at = (id: string, slots: number, value: number, code: string | null, country: string | null, city: string | null) => ({ ...v(id, slots, value, code, country), city });
  const all = [
    at("a", 600, 2, "DE", "Germany", "Frankfurt am Main"),
    at("b", 400, 3, "DE", "Germany", "Fechenheim"),
    at("c", 100, 4, "LT", "Lithuania", "Šiauliai"),
    at("d", 100, 1, "DE", "Germany", "Frankfurt (Oder)"),
    at("e", 100, 1, "CL", "Chile", "Santiago"),
    at("f", 1000, 9, "PE", "Peru", null),
  ];
  expect(byRegion(all, 2)).toEqual([
    { region: "FRA", place: "Frankfurt", leaders: 2, slots: 1000, value: 5, share: 0.25, rate: 5 },
    { region: "Šiauliai", place: "Lithuania", leaders: 1, slots: 100, value: 4, share: 0.2, rate: 40 },
    { region: "2 others", place: null, leaders: 2, slots: 200, value: 2, share: 0.1, rate: 10 },
    { region: "Not known", place: null, leaders: 1, slots: 1000, value: 9, share: 0.45, rate: 9 },
  ]);
});
