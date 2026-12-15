import "server-only";
import { readdir, readFile } from "node:fs/promises";
import path from "node:path";

// Snapshot mode: committed JSON files in web/snapshot/, written by `npm run snapshot` from real API
// answers. A missing file is "no snapshot", never an empty result. The files do not change while the
// server runs, so each is read and parsed once.
const DIR = path.join(process.cwd(), "snapshot");
const parsed = new Map<string, Promise<unknown>>();

async function read(name: string): Promise<unknown> {
  try {
    // shortcut: the shape is trusted, since the files are ours and committed; validate when they are generated outside this repo.
    return JSON.parse(await readFile(path.join(DIR, `${name}.json`), "utf8"));
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === "ENOENT") return null;
    throw e;
  }
}

/// The parsed snapshot `name` (web/snapshot/<name>.json), or null when there is none.
export function readSnapshot<T>(name: string): Promise<T | null> {
  if (!/^[A-Za-z0-9][A-Za-z0-9-]*$/.test(name)) throw new Error(`Bad snapshot name "${name}".`);
  let p = parsed.get(name);
  if (!p) parsed.set(name, (p = read(name)));
  return p as Promise<T | null>;
}

/// The mints the snapshot saved a token page for (it has their 24h answer).
export async function snapshotMints(): Promise<string[]> {
  const files = await readdir(DIR).catch(() => [] as string[]);
  return files.flatMap((f) => /^tokens-([1-9A-HJ-NP-Za-km-z]{32,44})-24h\.json$/.exec(f)?.[1] ?? []);
}
