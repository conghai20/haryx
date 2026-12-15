// The appearance: System (follows the OS, live), Light or Dark. The choice is kept in this browser.
export type ThemeMode = "system" | "light" | "dark";
const KEY = "haryx.theme";
const query = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)") : null;

function saved(): ThemeMode {
  try {
    const v = localStorage.getItem(KEY);
    return v === "light" || v === "dark" ? v : "system";
  } catch {
    return "system";
  }
}

class Theme {
  mode = $state<ThemeMode>(saved());

  apply = (): void => {
    const dark = this.mode === "dark" || (this.mode === "system" && !!query?.matches);
    document.documentElement.classList.toggle("dark", dark);
  };

  set(mode: ThemeMode): void {
    this.mode = mode;
    try {
      if (mode === "system") localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, mode);
    } catch {
      // Storage blocked: the choice lasts for this page only.
    }
    this.apply();
  }

  start(): void {
    this.apply();
    query?.addEventListener("change", this.apply);
  }
}

export const theme = new Theme();
