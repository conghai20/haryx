import { describe, expect, it } from "vitest";
import { SECTIONS, sectionFromHash } from "./sections";

describe("sectionFromHash", () => {
  it("opens the Overview with no hash or an unknown one", () => {
    expect(sectionFromHash("")).toBe("overview");
    expect(sectionFromHash("#nope")).toBe("overview");
  });

  it("opens the section the hash names", () => {
    for (const s of SECTIONS) expect(sectionFromHash(`#${s.id}`)).toBe(s.id);
  });

  it("lists the Overview first", () => {
    expect(SECTIONS[0].id).toBe("overview");
  });
});
