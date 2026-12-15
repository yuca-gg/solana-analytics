import { describe, expect, it } from "vitest";
import { decodeBase58, isArb, isSolanaAddress } from "./base58";

describe("decodeBase58", () => {
  it("decodes the known vectors", () => {
    expect(Array.from(decodeBase58("")!)).toEqual([]);
    expect(Array.from(decodeBase58("1")!)).toEqual([0]);
    expect(Array.from(decodeBase58("2g")!)).toEqual([0x61]); // "a"
    expect(new TextDecoder().decode(decodeBase58("StV1DL6CwTryKyV")!)).toBe("hello world");
  });
  it("refuses characters outside the alphabet", () => {
    for (const s of ["0", "O", "I", "l", "abc+"]) expect(decodeBase58(s)).toBeNull();
  });
});

describe("isSolanaAddress", () => {
  it("accepts 32-byte addresses", () => {
    expect(isSolanaAddress("So11111111111111111111111111111111111111112")).toBe(true); // wSOL mint
    expect(isSolanaAddress("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v")).toBe(true); // USDC mint
    expect(isSolanaAddress("11111111111111111111111111111111")).toBe(true); // system program, all zeros
    expect(isSolanaAddress("  EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v  ")).toBe(true);
  });
  it("refuses text of the right length that is not 32 bytes", () => {
    expect(isSolanaAddress("1".repeat(33))).toBe(false); // 33 zero bytes
    expect(isSolanaAddress("z".repeat(44))).toBe(false); // over 32 bytes
    expect(isSolanaAddress("z".repeat(32))).toBe(false); // 24 bytes
  });
  it("refuses bad characters and empty input", () => {
    expect(isSolanaAddress("")).toBe(false);
    expect(isSolanaAddress("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt10")).toBe(false);
  });
});

describe("isArb", () => {
  const sig = "3HLCVtHzyxrU6hnVehEBtBEgwFUirUBBGPeKJ6jpoBTNu28HNn92ckvmvtfegTC6QWq4XkXTTV3FK5XddYHqJHX";
  it("accepts a slot and a 64-byte signature", () => {
    expect(isArb("478823879", sig)).toBe(true);
  });
  it("refuses a malformed slot", () => {
    for (const s of ["", "0478823879", "-1", "1.5", "1e9", " 1", "9".repeat(16)]) expect(isArb(s, sig)).toBe(false);
  });
  it("refuses a malformed signature", () => {
    for (const s of ["", sig.slice(1), `${sig} `, `0${sig.slice(1)}`, "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"]) expect(isArb("1", s)).toBe(false);
  });
});
