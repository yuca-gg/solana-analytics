import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("server-only", () => ({}));
const api = await import("./atlasApi");

const answer = (status: number, body: unknown, headers: Record<string, string> = {}) =>
  vi.fn(async () => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } }));

beforeEach(() => {
  vi.stubEnv("ATLAS_API_URL", "https://api.test/");
  vi.stubEnv("ATLAS_API_KEY", "k");
});
afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("Atlas API client", () => {
  it("calls the contract's path with the key and query", async () => {
    const f = answer(200, { ok: true });
    vi.stubGlobal("fetch", f);
    await api.listTokens({ window: "7d", limit: 10 });
    const [url, init] = f.mock.calls[0] as unknown as [URL, RequestInit];
    expect(String(url)).toBe("https://api.test/public/v1/tokens?window=7d&limit=10");
    expect((init.headers as Record<string, string>)["x-api-key"]).toBe("k");
  });

  it("maps the contract's error shape", async () => {
    vi.stubGlobal("fetch", answer(404, { error: { code: "unknown_token", message: "no recorded activity" } }));
    await expect(api.getToken("So11111111111111111111111111111111111111112")).rejects.toMatchObject({ status: 404, code: "unknown_token" });
  });

  it("keeps Retry-After on 429", async () => {
    vi.stubGlobal("fetch", answer(429, { error: { code: "rate_limited", message: "slow down" } }, { "retry-after": "12" }));
    await expect(api.getMeta()).rejects.toMatchObject({ code: "rate_limited", retryAfter: 12 });
  });

  it("has no code for a body outside the contract, and status 0 when unreachable", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response("<html>bad gateway</html>", { status: 502 })));
    await expect(api.listSchedulers("1h")).rejects.toMatchObject({ status: 502, code: null });
    vi.stubGlobal("fetch", vi.fn(async () => Promise.reject(new TypeError("fetch failed"))));
    await expect(api.listSchedulers()).rejects.toMatchObject({ status: 0, code: null });
  });

  it("omits the key header when there is no key", async () => {
    vi.stubEnv("ATLAS_API_KEY", "");
    const f = answer(200, {});
    vi.stubGlobal("fetch", f);
    await api.getMeta();
    expect((f.mock.calls[0] as unknown as [URL, RequestInit])[1].headers).not.toHaveProperty("x-api-key");
  });
});
