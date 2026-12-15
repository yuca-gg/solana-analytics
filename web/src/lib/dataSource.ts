import "server-only";

// Where the Atlas's own figures come from. `snapshot` (the default) reads committed JSON
// from web/snapshot/ and needs no keys; `live` calls the Atlas API.
export type DataSource = "live" | "snapshot";

export function dataSource(): DataSource {
  const v = process.env.DATA_SOURCE ?? "snapshot";
  if (v === "live" || v === "snapshot") return v;
  throw new Error(`DATA_SOURCE must be "live" or "snapshot", not "${v}".`);
}
