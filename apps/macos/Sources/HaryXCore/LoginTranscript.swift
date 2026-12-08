import Foundation

/// What a `haryx ai login` run printed on its pseudo-terminal, cleaned for display, plus what the
/// sign-in window needs from it: the sign-in link and whether the run waits for input.
///
/// Terminal output arrives in arbitrary chunks (an escape sequence can be split across two), so the
/// raw bytes are kept and the whole transcript is cleaned again on every append. Login output is a
/// few lines, so that costs nothing.
public struct LoginTranscript: Sendable, Equatable {
    public private(set) var raw = ""
    public private(set) var text = ""

    public init() {}

    public mutating func append(_ chunk: String) {
        raw += chunk
        text = Self.clean(raw)
    }

    /// The last sign-in link printed (`claude auth login` prints one when the browser may not open).
    public var url: URL? {
        let matches = text.matches(of: /https:\/\/[^\s<>"']+/)
        return matches.last.flatMap { URL(string: String($0.output)) }
    }

    /// Claude Code asks for the code the sign-in page shows when it cannot receive it by itself.
    public var awaitingCode: Bool { lastLine.localizedCaseInsensitiveContains("paste code") }

    /// Claude Code rejected the pasted code and waits for Return to start a new sign-in.
    public var awaitingRetry: Bool { recentLines.contains { $0.contains("Enter to retry") } }

    /// Claude Code has the code and is finishing the sign-in.
    public var finishingSignIn: Bool { recentLines.contains { $0.contains("Finishing") } }

    /// The last few lines printed: where Claude Code's current state shows.
    private var recentLines: ArraySlice<Substring> { text.split(separator: "\n").suffix(3) }

    /// A yes/no question (haryx asks before replacing an occupied slot).
    public var awaitingAnswer: Bool { lastLine.contains("[y/N]") }

    public var lastLine: String {
        text.split(separator: "\n").last.map { $0.trimmingCharacters(in: .whitespaces) } ?? ""
    }

    /// The line to show when the run failed: haryx's `Error:` line, else the last line printed.
    public var failureMessage: String {
        let lines = text.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if let error = lines.last(where: { $0.hasPrefix("Error:") }) {
            return String(error.dropFirst("Error:".count)).trimmingCharacters(in: .whitespaces)
        }
        return lines.last ?? "Sign-in did not finish."
    }

    /// The line haryx printed on success ("Signed in Account 3: …" / "Added Account 4: …" /
    /// "Replaced the setup token in Account 5; …" / "Updated Codex account 2 (…)").
    public var successMessage: String? {
        text.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
            .last {
                $0.hasPrefix("Signed in") || $0.hasPrefix("Added") || $0.hasPrefix("Replaced")
                    || $0.hasPrefix("Updated credentials")
                    || $0.hasPrefix("Updated Codex account")
            }
    }

    /// Terminal output → plain text, by replaying it on a screen: text lands at the cursor, and the
    /// cursor moves a terminal would make are followed (CR, LF, backspace, tab; CSI `A` `B` `C` `D`
    /// `G` `H` `f`; erase `K` and `J`). Claude Code's renderer places words with `CSI n G` rather
    /// than spaces and redraws its spinner with `CSI 1 A`, so merely dropping escape sequences runs
    /// words together. Everything else (colours, modes, OSC hyperlinks, which keep their visible
    /// text) is dropped. Lines that are only a box frame (Claude Code's input box, drawn the full
    /// terminal width) are left out. Mirrors `clean` in the Windows app's `login.rs`.
    public static func clean(_ raw: String) -> String {
        var screen = Screen()
        let scalars = Array(raw.unicodeScalars)
        var i = 0
        while i < scalars.count {
            let c = scalars[i]
            i += 1
            switch c {
            case "\u{1B}": i = screen.escape(scalars, i)
            case "\r": screen.col = 0
            case "\n": screen.down(1, lineStart: true) // a pty sends "\r\n"; a bare one starts the line too
            case "\u{08}": screen.col = max(0, screen.col - 1)
            case "\t": screen.col = (screen.col / 8 + 1) * 8
            default: if c.value >= 0x20 && c.value != 0x7F { screen.put(Character(c)) }
            }
        }
        return screen.text
    }

    /// The pseudo-terminal `LoginSession` opens: wide enough that a sign-in link is never wrapped.
    public static let columns = 1000
    public static let rows = 50

    /// The lines written so far and the cursor. `top` is the line shown as the screen's first row,
    /// which `CSI row;col H` counts from.
    private struct Screen {
        var lines: [[Character]] = []
        var row = 0, col = 0, top = 0

        mutating func put(_ c: Character) {
            ensureRow()
            if lines[row].count <= col {
                lines[row] += Array(repeating: " ", count: col - lines[row].count)
                lines[row].append(c)
            } else {
                lines[row][col] = c
            }
            col = min(col + 1, LoginTranscript.columns - 1)
        }

        mutating func ensureRow() {
            while lines.count <= row { lines.append([]) }
        }

        mutating func down(_ n: Int, lineStart: Bool) {
            row += n
            if lineStart { col = 0 }
            if row >= top + LoginTranscript.rows { top = row + 1 - LoginTranscript.rows }
        }

        /// One escape sequence starting at `s[i]` (just after ESC). Returns the index after it.
        mutating func escape(_ s: [Unicode.Scalar], _ start: Int) -> Int {
            guard start < s.count else { return start }
            var i = start + 1
            switch s[start] {
            case "[":
                let paramsStart = i
                while i < s.count {
                    let c = s[i]
                    i += 1
                    if (0x40...0x7E).contains(c.value) {
                        var params = String.UnicodeScalarView()
                        params.append(contentsOf: s[paramsStart..<(i - 1)])
                        csi(Character(c), String(params))
                        break
                    }
                }
            case "]":
                while i < s.count {
                    let c = s[i]
                    i += 1
                    if c == "\u{07}" { break }
                    if c == "\u{1B}" { i += 1; break }
                }
            default:
                break
            }
            return i
        }

        mutating func csi(_ final: Character, _ params: String) {
            if let first = params.first, "?><=".contains(first) { return } // private modes: nothing drawn
            let nums = params.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
            func arg(_ k: Int) -> Int { k < nums.count ? nums[k] : 0 }
            let count = max(arg(0), 1)
            let lastCol = LoginTranscript.columns - 1
            switch final {
            case "A": row = max(row - count, top, 0)
            case "B": down(count, lineStart: false)
            case "C": col = min(col + count, lastCol)
            case "D": col = max(col - count, 0)
            case "G": col = min(count - 1, lastCol)
            case "H", "f":
                let target = top + max(arg(0), 1) - 1
                if target > row { down(target - row, lineStart: false) } else { row = target }
                col = min(max(arg(1), 1) - 1, lastCol)
            case "K": eraseLine(arg(0))
            case "J":
                if arg(0) == 0 {
                    eraseLine(0)
                    lines = Array(lines.prefix(row + 1))
                } else {
                    for r in lines.indices where r >= top { lines[r] = [] }
                }
            default: break
            }
        }

        /// `CSI K`: 0 erases to the end of the line, 1 to its start, 2 the whole line.
        mutating func eraseLine(_ mode: Int) {
            ensureRow()
            switch mode {
            case 0: lines[row] = Array(lines[row].prefix(col))
            case 1: for c in 0..<min(col + 1, lines[row].count) { lines[row][c] = " " }
            default: lines[row] = []
            }
        }

        var text: String {
            let last = max(row, lines.count - 1)
            guard last >= 0 else { return "" }
            return (0...last)
                .map { $0 < lines.count ? String(lines[$0]) : "" }
                .filter { !Self.isBoxFrame($0) }
                .joined(separator: "\n")
        }

        /// A line drawn only of box-drawing characters and spaces.
        static func isBoxFrame(_ line: String) -> Bool {
            let box: (Unicode.Scalar) -> Bool = { (0x2500...0x257F).contains($0.value) }
            return line.unicodeScalars.contains(where: box) && line.unicodeScalars.allSatisfy { $0 == " " || box($0) }
        }
    }
}
