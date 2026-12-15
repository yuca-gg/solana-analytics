import type { Schemas } from "@/lib/atlasApi";

export type App = Schemas["App"];

/// An app under this percentage of volume is not charted: one large back-run can set its rate and
/// its share of value.
export const MIN_SHARE = 1;

/// What the page derives from the API's rows: the totals over every app, which apps are
/// charted, and those ranked by rate, with the charted apps under the volume floor apart.
export function summarize(apps: readonly App[]) {
  const sum = (f: (a: App) => number) => apps.reduce((s, a) => s + f(a), 0);
  const volume = sum((a) => a.volume_usd);
  const value = sum((a) => a.backrun_value_usd);
  const charted = apps.filter((a) => a.volume_share >= MIN_SHARE);
  return {
    volume,
    value,
    backruns: sum((a) => a.backrun_count),
    trades: sum((a) => a.trades),
    /// USD per $1,000 over all apps together, or null without volume.
    rate: volume > 0 ? (value / volume) * 1000 : null,
    charted,
    rated: charted.filter((a): a is App & { leakage_rate: number } => a.leakage_rate != null).sort((x, y) => y.leakage_rate - x.leakage_rate),
    unrated: charted.filter((a) => a.leakage_rate == null),
  };
}
