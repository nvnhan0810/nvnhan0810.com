import { describe, expect, it } from "vitest";
import { formatDuration, shareState, validateTtl } from "../../domain/post";
import { Limits, FieldError } from "../../domain/constants";
import { NOW, activeShare } from "../helpers/fixtures";

describe("formatDuration", () => {
  it.each([
    [120, "2h 0m"],
    [90, "1h 30m"],
    [45, "45m"],
    [10080, "168h 0m"],
  ])("formats %i minutes", (minutes, expected) => {
    expect(formatDuration(minutes)).toBe(expected);
  });
});
describe("shareState", () => {
  const now = NOW.getTime();
  it("distinguishes no link from an expired link", () => {
    expect(shareState(null, now)).toEqual({ kind: "none" });
  });
  it("rounds remaining partial minutes up", () => {
    expect(shareState(activeShare(90), now + 1)).toEqual({
      kind: "active",
      duration: "1h 30m",
    });
  });
  it("honors server expiry despite clock skew", () => {
    expect(shareState({ ...activeShare(1), expired: true }, now)).toEqual({
      kind: "expired",
    });
  });
  it.each([0, -1])("expires locally with %i minutes left", (minutes) => {
    expect(shareState(activeShare(minutes), now)).toEqual({ kind: "expired" });
  });
});
describe("validateTtl", () => {
  it.each([Limits.TtlMinMinutes, Limits.TtlMaxMinutes])(
    "accepts %i minutes",
    (minutes) => expect(validateTtl(minutes)).toBeNull(),
  );
  it.each([0, 10081])("rejects %i minutes", (minutes) =>
    expect(validateTtl(minutes)).toBe(FieldError.OutOfRange),
  );
  it("requires whole minutes", () =>
    expect(validateTtl(1.5)).toBe(FieldError.Invalid));
});
