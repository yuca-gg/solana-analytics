import type { ComponentProps, ElementType, ReactNode } from "react";

const Tick = ({ at }: { at: string }) => (
  <svg className={`tick ${at}`} viewBox="0 0 11 11" aria-hidden="true">
    <path d="M5.5 0v11M0 5.5h11" stroke="currentColor" />
  </svg>
);

/// The survey plate: a bordered sheet with registration crosses at its four corners. Charts,
/// readings and tables that carry figures sit on one.
export function Plate<T extends ElementType = "div">({ as, className = "", children, ...rest }: { as?: T; className?: string; children: ReactNode } & Omit<ComponentProps<T>, "as" | "className" | "children">) {
  const As: ElementType = as ?? "div";
  return (
    <As className={`plate ${className}`.trim()} {...rest}>
      <Tick at="tl" />
      <Tick at="tr" />
      <Tick at="bl" />
      <Tick at="br" />
      {children}
    </As>
  );
}
