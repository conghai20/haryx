import { describe, expect, it } from "vitest";
import { phoneHero } from "./sections";

describe("phoneHero", () => {
  it("shows the full hero on Accounts", () => {
    expect(phoneHero("accounts", "ready")).toBe("full");
    expect(phoneHero("accounts", "locked")).toBe("full");
  });

  it("keeps other tabs to the one-line summary once the data is open", () => {
    for (const id of ["usage", "profiles", "team", "machines", "privacy"] as const) expect(phoneHero(id, "ready")).toBe("compact");
  });

  it("shows the full hero where a synced section waits on its gate", () => {
    for (const s of ["locked", "unlocking", "syncOff", "error", "decodeFailed"] as const) {
      expect(phoneHero("usage", s)).toBe("full");
      expect(phoneHero("profiles", s)).toBe("full");
    }
  });

  it("keeps Machines and Privacy compact behind a gate, since they work without Sync", () => {
    expect(phoneHero("machines", "locked")).toBe("compact");
    expect(phoneHero("privacy", "syncOff")).toBe("compact");
  });

  it("shows Team's gate in the hero only when Sync is off", () => {
    expect(phoneHero("team", "syncOff")).toBe("full");
    expect(phoneHero("team", "locked")).toBe("compact");
  });
});
