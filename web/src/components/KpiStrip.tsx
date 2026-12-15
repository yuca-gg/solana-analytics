import type { ReactNode } from "react";

export interface Kpi {
  label: string;
  value: ReactNode;
  /// The exact figure, or what it is a share of.
  note?: ReactNode;
}

/// The window's headline figures in one row, the first thing under a page's title.
export const KpiStrip = ({ items }: { items: readonly Kpi[] }) => (
  <dl className="kpis">
    {items.map((k) => (
      <div key={k.label}>
        <dt>{k.label}</dt>
        <dd className="num">{k.value}</dd>
        {k.note && <dd className="note">{k.note}</dd>}
      </div>
    ))}
  </dl>
);
