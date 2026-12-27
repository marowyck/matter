import { expect, test } from "vitest";
import { addDays, ago, bytes, dayKey, plural, when } from "./format";

test("sizes", () => {
  expect(bytes(0)).toBe("0 B");
  expect(bytes(1023)).toBe("1023 B");
  expect(bytes(1536)).toBe("1.5 KB");
  expect(bytes(300 * 1024 * 1024)).toBe("300 MB");
});

test("missing dates are not invented", () => {
  expect(when(null)).toBe("Unknown");
  expect(ago(null)).toBe("Unknown");
});

test("ages and counts", () => {
  expect(ago(0, 90_000)).toBe("1 min ago");
  expect(ago(0, 3 * 86_400_000)).toBe("3 d ago");
  expect(plural(1, "file")).toBe("1 file");
  expect(plural(1200, "file")).toBe("1,200 files");
});

test("days follow the local calendar", () => expect(dayKey(addDays(new Date(2026, 11, 31), 1))).toBe("2027-01-01"));
