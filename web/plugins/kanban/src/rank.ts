// The server's fractional ranks (model.rs `rank_between`), for guessing a
// move before the server answers.
const DIGITS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const digit = (c: string | undefined) => (c === undefined ? 0 : Math.max(0, DIGITS.indexOf(c)));

export function rankBetween(a?: string, b?: string): string {
  return mid(a ?? "", b || undefined);
}

function mid(a: string, b?: string): string {
  if (b !== undefined) {
    let n = 0;
    while (n < b.length && (a[n] ?? "0") === b[n]) n++;
    if (n > 0) return b.slice(0, n) + mid(a.slice(n), b.slice(n));
  }
  const da = digit(a[0]);
  const db = b !== undefined ? digit(b[0]) : DIGITS.length;
  if (db - da > 1) return DIGITS[Math.min(Math.ceil((da + db) / 2), db - 1)]!;
  if (b !== undefined && b.length > 1) return b[0]!;
  return DIGITS[da]! + mid(a.slice(1));
}
