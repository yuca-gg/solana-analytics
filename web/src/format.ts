// The Atlas's number, money and time formats. Every figure on every page goes through these, so a
// value reads the same wherever it appears. Times are always UTC.

const formats = new Map<string, Intl.NumberFormat>();
/// A cached en-US number formatter: building one per call costs tens of microseconds, and the lists
/// format thousands of figures.
export function fmt(options: Intl.NumberFormatOptions, v: number | bigint): string {
  const key = JSON.stringify(options);
  let f = formats.get(key);
  if (!f) formats.set(key, (f = new Intl.NumberFormat("en-US", options)));
  return f.format(v);
}

/// An exact decimal from an atomic amount (it can exceed 2^53), trailing zeros trimmed: "0.000045152".
export function units(atomic: string, decimals: number): string {
  const s = atomic.padStart(decimals + 1, "0");
  const frac = s.slice(s.length - decimals).replace(/0+$/, "");
  return fmt({}, BigInt(s.slice(0, s.length - decimals))) + (frac ? `.${frac}` : "");
}

/// A whole number with thousands separators: "1,258".
export const int = (v: number): string => fmt({}, Math.round(v));

/// Dollars to the cent: "$351.19".
export const exact = (v: number): string => `$${fmt({ minimumFractionDigits: 2, maximumFractionDigits: 2 }, v)}`;

/// Dollars, compact from $1,000 up: "$25.1K", "$642M", "$4.64B"; below, whole dollars from $100 and
/// cents under it.
export function money(v: number): string {
  if (v >= 1e3) {
    for (const [d, s] of [[1e3, "K"], [1e6, "M"], [1e9, "B"]] as const) {
      const x = v / d;
      const digits = x >= 100 ? 0 : x >= 10 ? 1 : 2;
      if (Number(x.toFixed(digits)) < 1000 || s === "B") return `$${x.toFixed(digits)}${s}`;
    }
  }
  return v >= 100 ? `$${Math.round(v)}` : exact(v);
}

/// A leakage rate, USD per $1,000: two significant digits under $1, so the long tail's small rates
/// stay readable ("$0.0011"), and fixed decimals above.
export function leak(v: number): string {
  if (v === 0) return "$0";
  if (v < 0.0001) return "<$0.0001";
  if (v >= 10) return `$${v.toFixed(1)}`;
  if (v >= 1) return `$${v.toFixed(2)}`;
  return `$${v.toPrecision(2)}`;
}

/// A share (0..1) as a whole percent that never shows a small share as 0%.
export const pct = (v: number): string => (v > 0 && v < 0.005 ? "<1%" : fmt({ style: "percent", maximumFractionDigits: 0 }, v));

/// A value already in percent (37.56) to 2 decimals: "37.56%".
export const pct2 = (v: number): string => `${fmt({ minimumFractionDigits: 2, maximumFractionDigits: 2 }, v)}%`;

/// A token price: cents from $1, four significant digits below.
export const price = (v: number): string => `$${fmt(v >= 1 ? { minimumFractionDigits: 2, maximumFractionDigits: 2 } : { maximumSignificantDigits: 4 }, v)}`;

/// A whole-dollar floor, thousands as K: "$417", "$10K".
export const floorTxt = (f: number): string => `$${f >= 1000 ? `${int(f / 1000)}K` : int(f)}`;

/// The first and last four characters of a key: "CiYj…ETCH".
export const shortKey = (k: string): string => `${k.slice(0, 4)}…${k.slice(-4)}`;

/// The marker on a mint CoinGecko has no coin for, when a listed coin has its name and symbol. It states
/// that and no more: the mint may be the same project's. The holders are the mint's own.
export const sameNameText = (holders: number | null): string =>
  `Name is on CoinGecko, mint is not${holders == null ? "" : ` · ${int(holders)} holder${holders === 1 ? "" : "s"}`}`;

/// The DEXes' own spellings of the API's kebab-case labels.
const DEX: Record<string, string> = {
  "1dex": "1DEX",
  "1inch-fusion": "1inch Fusion",
  aldrin: "Aldrin",
  "aldrin-v2": "Aldrin v2",
  alphaq: "AlphaQ",
  aquifer: "Aquifer",
  archer: "Archer",
  bisonfi: "BisonFi",
  bonkswap: "BonkSwap",
  "byreal-clmm": "Byreal CLMM",
  crema: "Crema",
  cropper: "Cropper",
  deriverse: "Deriverse",
  dexlab: "Dexlab",
  dnl: "DNL",
  dooar: "Dooar",
  flint: "Flint",
  fluxbeam: "FluxBeam",
  fusion: "Fusion",
  futarchy: "Futarchy",
  goonfi: "GoonFi",
  "goonfi-v2": "GoonFi v2",
  "goosefx-gamma": "GooseFX Gamma",
  guacswap: "GuacSwap",
  humidifi: "HumidiFi",
  "hylo-exchange": "Hylo Exchange",
  invariant: "Invariant",
  "jupiter-perp": "Jupiter Perps",
  "lifinity-v2": "Lifinity v2",
  manifest: "Manifest",
  mercurial: "Mercurial",
  "meteora-damm": "Meteora DAMM",
  "meteora-damm-v2": "Meteora DAMM v2",
  "meteora-dbc": "Meteora DBC",
  "meteora-dlmm": "Meteora DLMM",
  omnipair: "Omnipair",
  "openbook-v2": "OpenBook v2",
  "orca-v1": "Orca v1",
  "orca-v2": "Orca v2",
  "orca-whirlpool": "Orca Whirlpool",
  pancake: "PancakeSwap",
  penguin: "Penguin",
  perena: "Perena",
  phoenix: "Phoenix",
  pumpfun: "Pump.fun",
  pumpswap: "PumpSwap",
  "raydium-amm-v4": "Raydium AMM v4",
  "raydium-clmm": "Raydium CLMM",
  "raydium-cpmm": "Raydium CPMM",
  "raydium-launchlab": "Raydium LaunchLab",
  riptide: "Riptide",
  saber: "Saber",
  "saros-amm": "Saros AMM",
  "saros-dlmm": "Saros DLMM",
  scorch: "Scorch",
  solfi: "SolFi",
  "solfi-v2": "SolFi v2",
  "stabble-clmm": "Stabble CLMM",
  "stabble-stable": "Stabble Stable",
  "stabble-weighted": "Stabble Weighted",
  taurusfi: "TaurusFi",
  "tessera-v": "Tessera V",
  "token-swap": "Token Swap",
  woofi: "WOOFi",
  zerofi: "ZeroFi",
};
/// A DEX label as the pages name it: "raydium-cpmm" reads "Raydium CPMM". A label not in the table shows as it is.
export const dexName = (label: string): string => (Object.hasOwn(DEX, label) ? DEX[label] : label || "Not recorded");

/// A duration in its two largest units: "7 days 11 hours", "44 minutes".
export function span(seconds: number): string {
  const d = Math.floor(seconds / 86400);
  const h = Math.floor((seconds % 86400) / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const u = (v: number, w: string) => `${v} ${w}${v === 1 ? "" : "s"}`;
  return d ? `${u(d, "day")} ${u(h, "hour")}` : h ? `${u(h, "hour")} ${u(m, "minute")}` : u(m, "minute");
}

const utc = (o: Intl.DateTimeFormatOptions) => {
  const f = new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", ...o });
  return (t: string | number) => f.format(new Date(t));
};
/// "8 Dec, 18:22"
export const dayTime = utc({ day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
/// "8 Dec, 18:22:56"
export const dayTimeSec = utc({ day: "numeric", month: "short", hour: "2-digit", minute: "2-digit", second: "2-digit" });
/// "18:22"
export const hm = utc({ hour: "2-digit", minute: "2-digit" });
/// "18:22:56"
export const hms = utc({ hour: "2-digit", minute: "2-digit", second: "2-digit" });
/// "8 Dec 2026"
export const date = utc({ day: "numeric", month: "short", year: "numeric" });
/// "8 Dec 2026, 18:22:56"
export const dateTimeSec = utc({ day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit" });
