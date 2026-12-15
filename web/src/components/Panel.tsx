import type { ReactNode } from "react";

/// The dashboard's grid: 12 columns on a desktop, one on a phone. Panels say how many they take.
export const PanelGrid = ({ children }: { children: ReactNode }) => <div className="panels">{children}</div>;

/// One view of the data on its own surface. `hint` says what is measured, in one line; `action` is
/// a control that changes only this panel.
export function Panel({ title, hint, span = 12, action, className = "", children }: { title: string; hint?: ReactNode; span?: 4 | 5 | 6 | 7 | 8 | 12; action?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <section className={`panel span-${span} ${className}`.trim()}>
      <header className="panel-head">
        <div>
          <h2>{title}</h2>
          {hint && <p>{hint}</p>}
        </div>
        {action}
      </header>
      {children}
    </section>
  );
}
