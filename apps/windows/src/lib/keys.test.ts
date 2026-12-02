import { describe, expect, it } from "vitest";
import { dashboardShortcut, rovingTarget, slug } from "./keys";

const key = (init: Partial<KeyboardEvent>) =>
  ({ ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, key: "", code: "", ...init }) as KeyboardEvent;

describe("dashboardShortcut", () => {
  it("maps Ctrl+1..9 to the nth sidebar pane", () => {
    expect(dashboardShortcut(key({ ctrlKey: true, key: "1", code: "Digit1" }))).toEqual({ kind: "pane", index: 0 });
    expect(dashboardShortcut(key({ ctrlKey: true, key: "9", code: "Digit9" }))).toEqual({ kind: "pane", index: 8 });
  });

  it("maps Ctrl+] to the next account and Ctrl+Shift+] to the one with most headroom", () => {
    expect(dashboardShortcut(key({ ctrlKey: true, key: "]", code: "BracketRight" }))).toEqual({ kind: "switch" });
    expect(dashboardShortcut(key({ ctrlKey: true, shiftKey: true, key: "}", code: "BracketRight" }))).toEqual({
      kind: "switch",
      strategy: "best",
    });
  });

  it("maps Ctrl+R and F5 to refresh", () => {
    expect(dashboardShortcut(key({ ctrlKey: true, key: "r", code: "KeyR" }))).toEqual({ kind: "refresh" });
    expect(dashboardShortcut(key({ key: "F5", code: "F5" }))).toEqual({ kind: "refresh" });
  });

  it("ignores AltGr (Ctrl+Alt) and unmodified digits", () => {
    expect(dashboardShortcut(key({ ctrlKey: true, altKey: true, key: "1", code: "Digit1" }))).toBeNull();
    expect(dashboardShortcut(key({ key: "1", code: "Digit1" }))).toBeNull();
    expect(dashboardShortcut(key({ ctrlKey: true, key: "0", code: "Digit0" }))).toBeNull();
  });
});

describe("rovingTarget", () => {
  it("moves with the arrows and wraps", () => {
    expect(rovingTarget("ArrowDown", 0, 4)).toBe(1);
    expect(rovingTarget("ArrowDown", 3, 4)).toBe(0);
    expect(rovingTarget("ArrowUp", 0, 4)).toBe(3);
  });

  it("jumps with Home and End and ignores other keys", () => {
    expect(rovingTarget("Home", 2, 4)).toBe(0);
    expect(rovingTarget("End", 0, 4)).toBe(3);
    expect(rovingTarget("Tab", 1, 4)).toBeNull();
    expect(rovingTarget("ArrowDown", 0, 0)).toBeNull();
  });
});

describe("slug", () => {
  it("makes a valid id from a heading", () => {
    expect(slug("Set up")).toBe("set-up");
    expect(slug("HaryX")).toBe("haryx");
  });
});
