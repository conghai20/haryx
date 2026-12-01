// The shape `haryx add-token` accepts, checked as you type so the form can say what is wrong.
// Mirrors `token_format_problem` in the CLI, which has the final word, and macOS TokenFormat.

/** The token as it is sent: tokens hold no whitespace, so any pasted in is dropped. */
export const cleanToken = (raw: string): string => raw.replace(/\s+/g, "");

/** Why `raw` is not a setup token or API key; null when it is, or when nothing is typed yet. */
export function tokenProblem(raw: string): string | null {
  const token = cleanToken(raw);
  if (!token) return null;
  if (token.includes("#")) {
    return (
      "This is the sign-in code from the browser, not the token. Paste it into " +
      "`claude setup-token` in your terminal, then add the sk-ant-oat01-… token it prints."
    );
  }
  if (/^sk-ant-[A-Za-z0-9_-]+$/.test(token)) return null;
  return "Not a setup token or API key: expected sk-ant-oat01-… (from `claude setup-token`) or sk-ant-api03-….";
}
