// A brief confirmation after an action that changes nothing visible enough on its own (an invite
// revoked, a consent allowed, a rename saved). It clears itself; a newer message replaces it.
export const NOTICE_MS = 4000;

export class Notice {
  text = $state("");
  #timer: ReturnType<typeof setTimeout> | undefined;

  show(message: string) {
    clearTimeout(this.#timer);
    this.text = message;
    this.#timer = setTimeout(() => (this.text = ""), NOTICE_MS);
  }

  clear() {
    clearTimeout(this.#timer);
    this.text = "";
  }
}
