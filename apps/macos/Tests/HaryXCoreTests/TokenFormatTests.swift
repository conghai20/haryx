import Testing
@testable import HaryXCore

@Test func tokenFormatAcceptsSetupTokensAndAPIKeys() {
    #expect(TokenFormat.problem("sk-ant-oat01-Ab_9-xyzAA") == nil)
    #expect(TokenFormat.problem(" sk-ant-api03-Ab_9-xyzAA\n") == nil)
    #expect(TokenFormat.problem("") == nil)
}

@Test func tokenFormatNamesTheBrowserCode() {
    #expect(TokenFormat.problem("T6N70lLeqacj0Xabc#state123")?.contains("sign-in code") == true)
}

@Test func tokenFormatRejectsOtherShapes() {
    for bad in ["T6N70lLeqacj0X", "sk-ant-oat01-é", "oat01-abc"] {
        #expect(TokenFormat.problem(bad)?.hasPrefix("Not a setup token") == true, "\(bad)")
    }
}

@Test func setupTokenIsReadFromTheRunsOutput() {
    let output = "Paste code here if prompted > \n✓ Long-lived authentication token created successfully!\n\n"
        + "Your OAuth token (valid for 1 year):\n\nsk-ant-oat01-Ab_9-xyzAA\n\nStore this token securely."
    #expect(TokenFormat.setupToken(in: output) == "sk-ant-oat01-Ab_9-xyzAA")
    #expect(TokenFormat.setupToken(in: "Opening browser to sign in…") == nil)
}

/// The success screen of `claude setup-token` 2.1.x, with its words placed by cursor moves.
@Test func setupTokenIsReadFromTheSuccessScreen() {
    let screen = "\u{1B}[38;2;78;186;101m✔\u{1B}[39m \u{1B}[1mLong-lived\u{1B}[13Gauthentication token created\u{1B}[22m\r\r\n\r\r\n"
        + "\u{1B}[2GYour\u{1B}[7GOAuth\u{1B}[13Gtoken\u{1B}[19G(valid\u{1B}[26Gfor\u{1B}[30G1\u{1B}[32Gyear):\r\r\n\r\r\n"
        + "\u{1B}[2G\u{1B}[38;2;255;193;7msk-ant-oat01-Ab_9-xyzAA\u{1B}[39m\r\r\n\r\r\n"
        + "\u{1B}[2G\u{1B}[2mStore\u{1B}[8Gthis\u{1B}[13Gtoken\u{1B}[19Gsecurely.\u{1B}[22m\r\r\n"
    var transcript = LoginTranscript()
    transcript.append(screen)
    #expect(transcript.text.contains(" sk-ant-oat01-Ab_9-xyzAA"))
    #expect(TokenFormat.setupToken(in: transcript.raw) == "sk-ant-oat01-Ab_9-xyzAA")
    #expect(TokenFormat.setupToken(in: "sk-ant-oat02-Next_Gen") == "sk-ant-oat02-Next_Gen")
}

@Test func setupTokenSurvivesAScreenClearInTheRawOutput() {
    let raw = "\u{1B}[2GYour OAuth token:\r\r\n\u{1B}[38;2;1;2;3msk-ant-oat01-Ab_9-xyzAA\u{1B}[39m\r\r\n"
        + "\u{1B}[2J\u{1B}[3J\u{1B}[H"
    var transcript = LoginTranscript()
    transcript.append(raw)
    #expect(TokenFormat.setupToken(in: transcript.text) == nil)
    #expect(TokenFormat.setupToken(in: transcript.raw) == "sk-ant-oat01-Ab_9-xyzAA")
}
