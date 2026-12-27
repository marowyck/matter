import { expect, test } from "vitest";
import { bytes, when } from "./format";

test("sizes", () => {
  expect(bytes(0)).toBe("0 B");
  expect(bytes(1023)).toBe("1023 B");
  expect(bytes(1536)).toBe("1.5 KB");
  expect(bytes(300 * 1024 * 1024)).toBe("300 MB");
});

test("missing dates are not invented", () => expect(when(null)).toBe("Unknown"));
