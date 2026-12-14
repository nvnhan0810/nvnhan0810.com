// Assumed API (src/domain/countdown.ts): formatCountdown(msRemaining: number) -> string
// e.g. 2h -> "2h 0m", 90 min -> "1h 30m", 45 min -> "45m"; <= 0 -> "expired".
import { describe, expect, it } from "vitest";
import { formatCountdown } from "../../domain/countdown";

const MIN = 60_000;

describe("formatCountdown", () => {
  it("formats hours and minutes", () => {
    expect(formatCountdown(120 * MIN)).toMatch(/2\s*h(\s*0\s*m)?/);
    expect(formatCountdown(90 * MIN)).toMatch(/1\s*h\s*30\s*m/);
  });
  it("omits hours below one hour", () => {
    const text = formatCountdown(45 * MIN);
    expect(text).toMatch(/45\s*m/);
    expect(text).not.toMatch(/h/);
  });
  it("includes days for long shares (up to 10080 min = 7 days)", () => {
    expect(formatCountdown(10080 * MIN)).toMatch(/7\s*d|168\s*h/);
  });
  it("shows a sub-minute remainder as under a minute, not as zero or negative", () => {
    expect(formatCountdown(20_000)).toMatch(/<\s*1\s*m|less than|1\s*m/i);
  });
  it.each([0, -1, -5 * MIN])("reports expiry for %d ms", (ms) => {
    expect(formatCountdown(ms)).toMatch(/expired/i);
  });
});
