import Foundation

/// The shape `haryx add-token` accepts, checked as you type so the form can say what is wrong.
/// Mirrors `token_format_problem` in the CLI, which has the final word.
public enum TokenFormat {
    /// The token as it is sent: tokens hold no whitespace, so any pasted in is dropped.
    public static func cleaned(_ raw: String) -> String {
        raw.filter { !$0.isWhitespace }
    }

    /// The last setup token `claude setup-token` printed in `transcript`, if it printed one yet.
    /// Pass the raw output (`LoginTranscript.raw`): Claude Code may clear and repaint its screen
    /// after printing the token, which leaves it out of the cleaned text.
    public static func setupToken(in transcript: String) -> String? {
        // Any setup-token generation (`sk-ant-oat01-…` today), not only the current one.
        transcript.matches(of: /sk-ant-oat[0-9]{2}-[A-Za-z0-9_\-]+/).last.map { String($0.output) }
    }

    /// Why `raw` is not a setup token or API key; nil when it is, or when nothing is typed yet.
    public static func problem(_ raw: String) -> String? {
        let token = cleaned(raw)
        if token.isEmpty { return nil }
        if token.contains("#") {
            return "This is the sign-in code from the browser, not the token. Paste it into "
                + "`claude setup-token` in your terminal, then add the sk-ant-oat01-… token it prints."
        }
        let allowed = token.unicodeScalars.allSatisfy {
            $0.isASCII && (CharacterSet.alphanumerics.contains($0) || $0 == "-" || $0 == "_")
        }
        if token.hasPrefix("sk-ant-") && allowed { return nil }
        return "Not a setup token or API key: expected sk-ant-oat01-… (from `claude setup-token`) or sk-ant-api03-…."
    }
}
