import { describe, expect, it } from "vitest";
import { CLAUDE_RULE, CODEX_RULE, WAKE_CAP_RULE, clampThreshold, figure, previewCaption, previewTier, rangeText, stepThreshold } from "./threshold";

describe("threshold rule", () => {
  it("states each provider's range in the same form as macOS", () => {
    expect(rangeText(CLAUDE_RULE)).toBe("50–99.9%");
    expect(rangeText(CODEX_RULE)).toBe("50–100%");
    expect(rangeText(WAKE_CAP_RULE)).toBe("50–100%");
  });

  it("writes whole percents without a decimal", () => {
    expect(figure(90)).toBe("90");
    expect(figure(99.9)).toBe("99.9");
  });

  it("keeps a stepped value inside the range", () => {
    expect(stepThreshold(CLAUDE_RULE, 99, 1)).toBe(99.9);
    expect(stepThreshold(CLAUDE_RULE, 50, -1)).toBe(50);
    expect(stepThreshold(CODEX_RULE, 95, 1)).toBe(100);
    expect(clampThreshold(CODEX_RULE, 20)).toBe(50);
  });

  it("colours the preview by the line: cyan below, amber at or past it, red at the limit", () => {
    expect(previewTier(40, 90)).toBe("live");
    expect(previewTier(90, 90)).toBe("warn");
    expect(previewTier(86, 95)).toBe("warn");
    expect(previewTier(100, 90)).toBe("limit");
  });

  it("captions the reading against the line", () => {
    expect(previewCaption(42.4, "Work", 90, "switches")).toBe("Now 42% on Work · switches at 90%");
    expect(previewCaption(null, null, 90, "skips")).toBe("No reading yet · skips at 90%");
  });
});
