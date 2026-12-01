import Foundation
import Testing
@testable import HaryXCore

/// Captured from `claude auth login` on a pseudo-terminal (ESC/BEL written out).
private let claudeLoginOutput =
    "\u{04}\u{08}\u{08}Opening browser to sign in…\r\n"
    + "If the browser didn't open, visit:\r\n"
    + "\u{1B}]8;;https://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com\u{07}"
    + "\u{1B}[94mhttps://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com\u{1B}[39m\u{1B}]8;;\u{07}\r\n"
    + "Paste code here if prompted > "

@Test func cleansClaudeLoginOutputAndFindsLink() {
    var t = LoginTranscript()
    t.append(claudeLoginOutput)
    #expect(t.text == """
    Opening browser to sign in…
    If the browser didn't open, visit:
    https://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com
    Paste code here if prompted > 
    """)
    #expect(t.url?.absoluteString == "https://claude.ai/oauth/authorize?code=true&login_hint=a%40x.com")
    #expect(t.awaitingCode)
}

@Test func escapeSequenceSplitAcrossChunks() {
    var t = LoginTranscript()
    t.append("a\u{1B}[3")
    t.append("9mb\r\n")
    #expect(t.text == "ab\n")
}

@Test func ptyDoubleCarriageReturnKeepsTheLine() {
    #expect(LoginTranscript.clean("visit:\r\r\nhttps://x\r\r\n") == "visit:\nhttps://x\n")
}

@Test func bareCarriageReturnOverwritesTheLine() {
    #expect(LoginTranscript.clean("one\nwait 1\rwait 2\r\n") == "one\nwait 2\n")
}

@Test func reportsHaryxOutcome() {
    var ok = LoginTranscript()
    ok.append("Signed in Account 3: a@x.com [Team]\r\n")
    #expect(ok.successMessage == "Signed in Account 3: a@x.com [Team]")

    var merged = LoginTranscript()
    merged.append("Added Account 5: c@x.com [Team]\r\nReplaced the setup token in Account 5; its settings were kept.\r\n")
    #expect(merged.successMessage == "Replaced the setup token in Account 5; its settings were kept.")

    var failed = LoginTranscript()
    failed.append("Paste code here if prompted > \r\nError: You signed in as b@x.com, but Account-3 is a@x.com.\r\n")
    #expect(failed.failureMessage == "You signed in as b@x.com, but Account-3 is a@x.com.")
    #expect(!failed.awaitingCode)
}

@Test func detectsOverwriteQuestion() {
    var t = LoginTranscript()
    t.append("Slot 2 already occupied\r\nOverwrite slot 2? [y/N] ")
    #expect(t.awaitingAnswer)
}

/// `claude setup-token` as it draws on a pseudo-terminal (captured, URL shortened): words placed
/// with `CSI n G`, a spinner redrawn one row up, and a full-width input box.
private let setupTokenOutput = "\u{1B}[?2026h\u{1B}[2G\u{1B}[1mThis\u{1B}[7Gwill\u{1B}[12Gguide\u{1B}[18Gyou\u{1B}[22m\r\r\n\r\r\n"
    + "\u{1B}[2G\u{1B}[38;2;255;255;255m·\u{1B}[4G\u{1B}[39mOpening\u{1B}[12Gbrowser\r\r\n"
    + "\u{1B}[?2026l\u{1B}[?2026h\r\u{1B}[1C\u{1B}[1A\u{1B}[38;2;255;255;255m✢\u{1B}[39m\r\r\n"
    + "\r\u{1B}[1C\u{1B}[1ABrowser didn't open?\u{1B}[23GUse the URL\r\r\n\r\r\n"
    + "\u{1B}]8;id=1;https://claude.ai/oauth/authorize?x=1\u{07}https://claude.ai/oauth/authorize?x=1\u{1B}]8;;\u{07}\r\r\n\r\r\n"
    + "\u{1B}[2GPaste\u{1B}[8Gcode\u{1B}[13Ghere\u{1B}[18Gif\u{1B}[21Gprompted\r\r\n"
    + "\u{1B}[2G╭──────╮\r\r\n\u{1B}[2G│\u{1B}[1000G│\r\r\n\u{1B}[2G╰──────╯\r\r\n"
    + "\u{1B}[3C\u{1B}[2A\u{1B}[?25h\u{1B}[?2026l"

@Test func replaysClaudeCodeCursorMovesAsSpacesAndLines() {
    var t = LoginTranscript()
    t.append(setupTokenOutput)
    #expect(t.text == " This will guide you\n\n Browser didn't open? Use the URL\n\nhttps://claude.ai/oauth/authorize?x=1\n\n Paste code here if prompted")
    #expect(t.url?.absoluteString == "https://claude.ai/oauth/authorize?x=1")
    #expect(t.awaitingCode)
}

@Test func tellsARejectedCodeFromOneBeingFinished() {
    var finishing = LoginTranscript()
    finishing.append("\u{1B}[2GPaste\u{1B}[8Gcode\u{1B}[13Ghere\u{1B}[18Gif\u{1B}[21Gprompted\r\r\n\u{1B}[2G✶\u{1B}[4GFinishing\u{1B}[14Gsign-in…\r\r\n")
    #expect(finishing.finishingSignIn)
    #expect(!finishing.awaitingRetry)
    var rejected = LoginTranscript()
    rejected.append("✘ OAuth error: That code wasn't accepted.\r\n\r\n\u{1B}[2GPress\u{1B}[8GEnter\u{1B}[14Gto\u{1B}[17Gretry\r\n")
    #expect(rejected.awaitingRetry)
    #expect(!rejected.finishingSignIn)
}

@Test func erasesToTheEndOfTheLine() {
    #expect(LoginTranscript.clean("abcdef\r\u{1B}[3C\u{1B}[K\r\n") == "abc\n")
}
