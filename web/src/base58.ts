// A Solana address is 32 bytes written in base58. The length of the text alone (32 to 44
// characters) does not prove it decodes to 32 bytes, so the mint check decodes it.

const ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const INDEX = new Map([...ALPHABET].map((c, i) => [c, i]));

/// The bytes `s` encodes in base58, or null when it holds a character outside the alphabet.
export function decodeBase58(s: string): Uint8Array | null {
  const bytes: number[] = []; // little-endian accumulator
  for (const c of s) {
    let carry = INDEX.get(c);
    if (carry === undefined) return null;
    for (let i = 0; i < bytes.length; i++) {
      carry += bytes[i] * 58;
      bytes[i] = carry & 0xff;
      carry >>= 8;
    }
    while (carry > 0) {
      bytes.push(carry & 0xff);
      carry >>= 8;
    }
  }
  // each leading "1" is a leading zero byte
  for (let i = 0; i < s.length && s[i] === "1"; i++) bytes.push(0);
  return Uint8Array.from(bytes.reverse());
}

/// True when `s` (trimmed) is a base58 string that decodes to exactly 32 bytes: a Solana address.
export function isSolanaAddress(s: string): boolean {
  const t = s.trim();
  if (t.length < 32 || t.length > 44) return false;
  return decodeBase58(t)?.length === 32;
}

/// True when the two parts of an arb's address are a slot number and a transaction signature: 64 bytes
/// in base58, which takes 64 to 88 characters.
export const isArb = (slot: string, signature: string): boolean =>
  /^(0|[1-9]\d{0,14})$/.test(slot) && signature.length <= 88 && decodeBase58(signature)?.length === 64;
