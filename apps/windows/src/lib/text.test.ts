import { describe, expect, it } from "vitest";
import { bytesText, hookSummary, liveUsageCaption, middleTruncate, relativeTime, tildePath, wakeFailedSignedOut, wakeResultText, wakeStatusLine } from "./text";

describe("text", () => {
  it("shows the home folder as ~", () => {
    expect(tildePath(String.raw`C:\Users\hai\code\haryx`)).toBe(String.raw`~\code\haryx`);
    expect(tildePath("/Users/hai/code")).toBe("~/code");
    expect(tildePath(String.raw`D:\work`)).toBe(String.raw`D:\work`);
  });

  it("cuts long names in the middle so shared prefixes stay apart", () => {
    expect(middleTruncate("Dep1pj.claude03@ml.vn-cubesystem.com", 20)).toBe("Dep1pj.cla…ystem.com");
    expect(middleTruncate("short@x.io", 20)).toBe("short@x.io");
  });

  it("says a wake row's last and next wake relative to now", () => {
    const now = Date.parse("2026-12-02T12:00:00Z");
    expect(wakeStatusLine({ lastWakeAt: "2026-12-02T10:00:00Z", nextDue: "2026-12-02T12:34:00Z" }, now)).toBe(
      "Woke 2 hr ago · next in 34 min",
    );
    expect(wakeStatusLine({}, now)).toBe("No wake yet");
  });

  it("says times relative to now", () => {
    const now = 1_000_000_000_000;
    expect(relativeTime(now - 2 * 3_600_000, now)).toBe("2 hr ago");
    expect(relativeTime(now + 34 * 60_000, now)).toBe("in 34 min");
    expect(relativeTime(now - 10_000, now)).toBe("just now");
    expect(relativeTime(now + 3 * 86_400_000, now)).toBe("in 3 days");
  });

  it("names wake results; disabled means the account is out of rotation", () => {
    expect(wakeResultText("skip:disabled")).toBe("Skipped: out of rotation");
    expect(wakeResultText("skip:weekly-cap")).toBe("Skipped: weekly cap");
    expect(wakeResultText("failed:http-429")).toBe("Failed: http 429");
    expect(wakeResultText("not-due")).toBe("Not due");
    expect(wakeResultText(null)).toBe("—");
  });

  it("shortens hook commands to the script and its arguments", () => {
    const cmd = "[ ! -f '/Users/hai/.claude/skills/impeccable/scripts/impeccable' ] || '/Users/hai/.claude/skills/impeccable/scripts/impeccable' hook";
    expect(hookSummary(cmd)).toBe("impeccable hook");
    expect(hookSummary("codegraph prompt-hook")).toBe("codegraph prompt-hook");
    expect(hookSummary(String.raw`node C:\Users\hai\x.js`)).toBe(String.raw`node ~\x.js`);
  });

  it("names the script a hook runs, not the paths given as flag values", () => {
    const cmd =
      "'/Users/hai/.caveman/bin/caveman-proxy' native-hook claude --adapter '/Users/hai/.nvm/lib/node_modules/cli/dist/native-hook-fast.js' --node '/Users/hai/.nvm/bin/node'";
    expect(hookSummary(cmd)).toBe("caveman-proxy native-hook claude");
  });
});

describe("liveUsageCaption", () => {
  it("says what the statusline shows", () => {
    expect(liveUsageCaption(null)).toBe("Checking…");
    expect(liveUsageCaption({ installed: true, command: "x", previous: "line.sh" })).toBe("Your statusline still shows: line.sh");
    expect(liveUsageCaption({ installed: true, command: "x", previous: null })).toBe("The statusline shows 5-hour and weekly use.");
    expect(liveUsageCaption({ installed: false, command: "mine", previous: null })).toBe("Keeps your statusline (mine) showing.");
    expect(liveUsageCaption({ installed: false, command: null, previous: null })).toBe("Adds a statusline with 5-hour and weekly use.");
  });
});

describe("wake failures", () => {
  it("offers sign-in for a signed-out failure only", () => {
    expect(wakeFailedSignedOut("failed:http 401")).toBe(true);
    expect(wakeFailedSignedOut("failed:timeout")).toBe(false);
    expect(wakeFailedSignedOut("woke")).toBe(false);
  });

  it("writes sizes in the Profiles pane's units", () => {
    expect(bytesText(512)).toBe("512 bytes");
    expect(bytesText(1536)).toBe("1.5 KB");
  });
});
