import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  ask: vi.fn(),
  message: vi.fn(),
  account: { unlocked: true, syncConsent: true as boolean | null },
  prefs: { syncEnabled: true },
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: mocks.ask, message: mocks.message }));
vi.mock("./haryx.svelte", () => ({ haryxAccount: mocks.account }));
vi.mock("./store.svelte", () => ({ store: { prefs: mocks.prefs } }));

import { REMOVE_EVERYWHERE, askRemove } from "./remove";

describe("askRemove", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.account.unlocked = true;
    mocks.prefs.syncEnabled = true;
  });

  it("offers every machine while sync is on, and adds the flag only for that button", async () => {
    mocks.message.mockResolvedValueOnce(REMOVE_EVERYWHERE).mockResolvedValueOnce("Remove from this PC").mockResolvedValueOnce("Cancel");
    expect(await askRemove("Work", "Forgets it.")).toEqual(["--everywhere"]);
    expect(await askRemove("Work", "Forgets it.")).toEqual([]);
    expect(await askRemove("Work", "Forgets it.")).toBeNull();
  });

  it("asks about this PC alone when sync is locked, off, or the account does not sync", async () => {
    mocks.ask.mockResolvedValue(true);
    expect(await askRemove("Work", "Forgets it.", false)).toEqual([]);
    mocks.prefs.syncEnabled = false;
    expect(await askRemove("Work", "Forgets it.")).toEqual([]);
    mocks.prefs.syncEnabled = true;
    mocks.account.unlocked = false;
    mocks.ask.mockResolvedValue(false);
    expect(await askRemove("Work", "Forgets it.")).toBeNull();
    expect(mocks.message).not.toHaveBeenCalled();
  });
});
