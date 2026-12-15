import type { Schemas } from "@/lib/atlasApi";

// What the validators page works out from the API's rows.

export type Validator = Schemas["Validator"];

/// Under this many leader slots, 50 turns of four, one large arb sets a rate per 1,000 slots.
export const MIN_SLOTS = 200;

const sum = <T>(xs: readonly T[], f: (x: T) => number) => xs.reduce((s, x) => s + f(x), 0);
export const slotsOf = (vs: readonly Validator[]) => sum(vs, (v) => v.leader_slots);
export const valueOf = (vs: readonly Validator[]) => sum(vs, (v) => v.arb_value_usd);

/// The leaders by rank of leader slots, with each group's part of all slots and of all arb value (0 to 1).
export function bySlots(vs: readonly Validator[]) {
  const sorted = [...vs].sort((a, b) => b.leader_slots - a.leader_slots);
  const [slots, value] = [slotsOf(vs), valueOf(vs)];
  return [[0, 10], [10, 50], [50, 200], [200, Infinity]].flatMap(([from, to]) => {
    const g = sorted.slice(from, to);
    if (!g.length) return [];
    return [{ label: from ? `${from + 1} to ${from + g.length}` : `Top ${g.length}`, leaders: g.length, slots: slotsOf(g) / slots, value: value > 0 ? valueOf(g) / value : 0 }];
  });
}

/// How many leaders it takes, most arb value first, to reach half of it.
export function holdingHalf(vs: readonly Validator[]): number {
  let left = valueOf(vs) / 2;
  if (left === 0) return 0;
  return [...vs].sort((a, b) => b.arb_value_usd - a.arb_value_usd).findIndex((v) => (left -= v.arb_value_usd) <= 0) + 1;
}

/// One name per country: the location data spells some of them in two ways.
const NAMES = new Intl.DisplayNames(["en"], { type: "region" });
export const countryOf = (v: Validator): string | null => (v.country_code ? (NAMES.of(v.country_code) ?? v.country) : v.country);

/// The hubs leaders gather in, by the code networks use for them: the location data names the suburb an
/// address is in. Every town listed is within 55 km of its hub.
const HUBS: [code: string, name: string, country: string, towns: string[]][] = [
  ["FRA", "Frankfurt", "DE", ["Frankfurt", "Frankfurt am Main", "Fechenheim", "Hattersheim", "Limburg an der Lahn", "Offenbach", "Rödelheim", "Rüsselsheim am Main"]],
  ["AMS", "Amsterdam", "NL", ["Amsterdam", "Benschop", "Haarlem", "Woerden"]],
  ["LON", "London", "GB", ["London", "Bexley", "City of London", "Slough", "Whitechapel"]],
  ["NYC", "New York", "US", ["New York", "Newark", "Piscataway", "Secaucus", "Staten Island"]],
  ["IAD", "Ashburn", "US", ["Ashburn", "Sterling"]],
  ["CHI", "Chicago", "US", ["Chicago", "Elk Grove Village"]],
  ["DFW", "Dallas", "US", ["Dallas", "Plano", "Richardson"]],
  ["SLC", "Salt Lake City", "US", ["Salt Lake City", "Bluffdale", "Draper", "Ogden"]],
  ["LAX", "Los Angeles", "US", ["Los Angeles"]],
  ["TYO", "Tokyo", "JP", ["Tokyo", "Chiyoda City", "Shinagawa"]],
  ["SIN", "Singapore", "SG", ["Singapore"]],
  ["HKG", "Hong Kong", "HK", ["Hong Kong", "Lau Fau Shan", "Quarry Bay", "Tsuen Wan"]],
  ["STO", "Stockholm", "SE", ["Stockholm"]],
  ["DUB", "Dublin", "IE", ["Dublin"]],
  ["PAR", "Paris", "FR", ["Paris", "Aubervilliers"]],
];
const HUB = new Map(HUBS.flatMap(([code, name, country, towns]) => towns.map((t) => [`${country} ${t}`, { region: code, place: name }] as const)));

/// The leaders added up by hub, or by city outside one, most arb value first: the first `keep`, the others
/// in one row, and those with no city recorded.
export function byRegion(vs: readonly Validator[], keep: number) {
  const by = new Map<string, { region: string; place: string | null; g: Validator[] }>();
  const unknown: Validator[] = [];
  for (const v of vs) {
    if (!v.city) {
      unknown.push(v);
      continue;
    }
    const at = HUB.get(`${v.country_code} ${v.city}`) ?? { region: v.city, place: countryOf(v) };
    const k = `${at.region} ${at.place}`;
    const row = by.get(k);
    if (row) row.g.push(v);
    else by.set(k, { ...at, g: [v] });
  }
  const sorted = [...by.values()].sort((a, b) => valueOf(b.g) - valueOf(a.g));
  const groups = sorted.slice(0, keep);
  const rest = sorted.slice(keep);
  if (rest.length) groups.push({ region: `${rest.length} other${rest.length === 1 ? "" : "s"}`, place: null, g: rest.flatMap((r) => r.g) });
  if (unknown.length) groups.push({ region: "Not known", place: null, g: unknown });
  const all = valueOf(vs);
  return groups.map(({ region, place, g }) => {
    const [slots, value] = [slotsOf(g), valueOf(g)];
    return { region, place, leaders: g.length, slots, value, share: all > 0 ? value / all : 0, rate: slots > 0 ? (value / slots) * 1000 : 0 };
  });
}
