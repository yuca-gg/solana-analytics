/// The columns the list ranks by, with the API's names, always descending.
export const SORTS = [
  ["leakage_rate", "Leakage"],
  ["arb_value_usd", "Arb value"],
  ["volume_usd", "Non-wash volume"],
  ["arb_count", "Arbs"],
  ["unique_searchers", "Searchers"],
  ["pool_count", "Pools"],
] as const;
export type SortKey = (typeof SORTS)[number][0];
