// Targets the share countdown helpers in src/domain/post.ts (no domain/countdown.ts exists):
//   shareState(share, now) -> state for a post's share (null share, active, expired)
//   formatDuration(minutes) -> "2h", "1h 30m", "45m", "7d" style text
// shareState's return shape is not pinned down, so assertions look at its serialised form.
import { describe, expect, it } from "vitest";
import { formatDuration, shareState } from "../../domain/post";
import { NOW, activeShare, expiredShare } from "../helpers/fixtures";

const MINUTES_PER_DAY = 1440;
const MAX_SHARE_MINUTES = 10080;
const stateText = (value: unknown): string => JSON.stringify(value);

describe("formatDuration", () => {
  it("formats hours and minutes", () => {
    expect(formatDuration(120)).toMatch(/2\s*h(\s*0\s*m)?/);
    expect(formatDuration(90)).toMatch(/1\s*h\s*30\s*m/);
  });
  it("omits hours below one hour", () => {
    const text = formatDuration(45);
    expect(text).toMatch(/45\s*m/);
    expect(text).not.toMatch(/h/);
  });
  it("includes days for the longest share (10080 min = 7 days)", () => {
    expect(formatDuration(MAX_SHARE_MINUTES)).toMatch(/7\s*d|168\s*h/);
    expect(MAX_SHARE_MINUTES / MINUTES_PER_DAY).toBe(7);
  });
});

describe("shareState", () => {
  it("reports the remaining time for an active share", () => {
    expect(stateText(shareState(activeShare(90), NOW))).toMatch(
      /1\s*h\s*30\s*m/,
    );
  });
  it("reports an expired share", () => {
    expect(stateText(shareState(expiredShare(), NOW))).toMatch(/expired/i);
  });
  it("treats a share whose expires_at has passed as expired even when `expired` is false", () => {
    const lapsed = {
      ...activeShare(1),
      expires_at: new Date(NOW.getTime() - 1).toISOString(),
    };
    expect(stateText(shareState(lapsed, NOW))).toMatch(/expired/i);
  });
  it("does not report an active share as expired", () => {
    expect(stateText(shareState(activeShare(45), NOW))).not.toMatch(/expired/i);
  });
});
