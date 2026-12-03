import { describe, expect, it } from "vitest";
import { desktopAction, desktopHelp, desktopTarget, type DesktopRow } from "./desktop";

const row = (over: Partial<DesktopRow> = {}): DesktopRow => ({
  number: 1,
  email: "a@x.com",
  uuid: "u1",
  folder: "C:\\d\\u1",
  folderExists: true,
  signedInUuid: "u1",
  mismatch: false,
  processIds: [],
  ...over,
});

describe("desktopTarget", () => {
  it("is ready when the folder has signed in", () => {
    expect(desktopTarget(1, [row()])).toBe("ready");
  });
  it("sets up a missing or never signed-in folder", () => {
    expect(desktopTarget(1, [row({ folderExists: false, signedInUuid: null })])).toBe("setUp");
    expect(desktopTarget(1, [row({ signedInUuid: null })])).toBe("setUp");
  });
  it("is running when a Desktop runs on the folder", () => {
    expect(desktopTarget(1, [row({ processIds: [42] })])).toBe("running");
  });
  it("leaves a folder signed into another account alone, even while it runs", () => {
    expect(desktopTarget(1, [row({ mismatch: true, processIds: [42] })])).toBe("mismatch");
  });
  it("is unavailable without a folder or a row", () => {
    expect(desktopTarget(1, [row({ uuid: null, folder: null })])).toBe("unavailable");
    expect(desktopTarget(2, [row()])).toBe("unavailable");
  });
});

describe("desktopAction", () => {
  it("names the button for each target and hides it otherwise", () => {
    expect(desktopAction("setUp")).toBe("Set Up Desktop");
    expect(desktopAction("ready")).toBe("Open Desktop");
    expect(desktopAction("running")).toBe("Show Desktop");
    expect(desktopAction("mismatch")).toBeNull();
    expect(desktopAction("unavailable")).toBeNull();
  });
});

describe("desktopHelp", () => {
  it("explains a mismatch", () => {
    expect(desktopHelp("mismatch", "a@x.com")).toMatch(/another account/);
  });
});
