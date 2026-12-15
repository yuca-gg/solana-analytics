// The windows every figure is measured over, and how the pages name them. The strings are the
// API's and the URL's `?window=` values.
export const WINDOWS = ["1h", "24h", "7d", "30d"] as const;
export type TimeWindow = (typeof WINDOWS)[number];
export const DEFAULT_WINDOW: TimeWindow = "24h";

export const SECS: Record<TimeWindow, number> = { "1h": 3600, "24h": 86400, "7d": 604800, "30d": 2592000 };
/// "24 hours", as in "24 hours to 8 Dec, 18:22 UTC".
export const SPAN: Record<TimeWindow, string> = { "1h": "1 hour", "24h": "24 hours", "7d": "7 days", "30d": "30 days" };
/// "24-hour", as in "the 24-hour window".
export const WNAME: Record<TimeWindow, string> = { "1h": "1-hour", "24h": "24-hour", "7d": "7-day", "30d": "30-day" };

export const isTimeWindow = (v: unknown): v is TimeWindow => typeof v === "string" && (WINDOWS as readonly string[]).includes(v);

/// A window read from untrusted input (the URL): unknown or missing values fall back to the default.
export const parseWindow = (v: unknown): TimeWindow => (isTimeWindow(v) ? v : DEFAULT_WINDOW);

/// The query string that keeps a window in a link: empty for the default.
export const windowQuery = (w: TimeWindow): string => (w === DEFAULT_WINDOW ? "" : `?window=${w}`);
