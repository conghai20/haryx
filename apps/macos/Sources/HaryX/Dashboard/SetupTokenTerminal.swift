import AppKit
import HaryXCore
import SwiftUI

/// `claude setup-token`, run in the Add Setup Token sheet on a terminal the app owns: its sign-in
/// link, a field for the code the browser shows, and its output. The token it prints goes to
/// `onToken`, so the browser's sign-in code is never mistaken for it.
struct SetupTokenTerminal: View {
    let onToken: (String) -> Void

    @Environment(AppStore.self) private var store
    @State private var session: LoginSession?
    @State private var startError: String?
    @State private var code = ""
    @State private var copied = false
    @State private var tokenCopied = false
    /// Set when a code went to the run, until its output moves on; or why sending failed.
    @State private var sendNote: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let startError {
                Text(startError).font(.callout).foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            } else if let session {
                status(session)
                if let printed = TokenFormat.setupToken(in: session.transcript.raw) { tokenBox(printed) }
                if session.state.isRunning {
                    if let url = session.transcript.url { link(url) }
                    if session.transcript.awaitingRetry {
                        Button("Retry") { send(line: "") }.controlSize(.small)
                    } else {
                        HStack {
                            TextField("Code from the browser", text: $code)
                                .textFieldStyle(.roundedBorder).font(.body.monospaced())
                                .onSubmit { send(line: code) }
                            Button("Send") { send(line: code) }
                                .disabled(code.trimmingCharacters(in: .whitespaces).isEmpty)
                        }
                        .controlSize(.small)
                    }
                    if let sendNote {
                        Text(sendNote).font(.caption).foregroundStyle(.secondary)
                    }
                }
                if case .failed = session.state, let missing = claudeMissing {
                    // `env` could not find `claude`: say so with doctor's fix.
                    Text(LocalizedStringKey("\(missing.message) \(missing.fix)")).font(.callout)
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Install Claude Code") { store.installClaude() }.controlSize(.small)
                }
                output(session)
            }
        }
        .onChange(of: session?.state) { _, state in
            if case .failed = state { Task { await store.checkClaudeSetup() } }
        }
        .onChange(of: session.flatMap { TokenFormat.setupToken(in: $0.transcript.raw) }) { _, printed in
            if let printed { onToken(printed) }
        }
        .onChange(of: session?.transcript.text) { sendNote = nil }
        .onAppear(perform: start)
        .onDisappear { session?.cancel() }
    }


    private func status(_ session: LoginSession) -> some View {
        let text: String = switch session.state {
        case .running:
            if session.transcript.awaitingRetry {
                "Claude Code didn't accept that code (its message is below). Retry opens a new sign-in; use the code from that one."
            } else if session.transcript.finishingSignIn {
                "Code received. Claude Code is finishing the sign-in…"
            } else if session.transcript.text.contains("prompted") {
                "Sign in in the browser, then paste the code it shows here — not into Token."
            } else {
                "Starting claude setup-token… your browser should open."
            }
        case .succeeded:
            TokenFormat.setupToken(in: session.transcript.raw) == nil
                ? "claude setup-token finished without printing a token."
                : "Token received and filled in below."
        case .failed:
            "claude setup-token failed. Its output is below."
        case .cancelled:
            "Cancelled."
        }
        return Text(text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    /// The token the run printed, whole and selectable, with a Copy button: it is also filled in
    /// below, but this is the place to read or keep it.
    private func tokenBox(_ printed: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("Setup token", systemImage: "key.fill").font(.callout.bold()).foregroundStyle(Brand.cyanText)
            Text(printed)
                .font(.caption.monospaced()).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                Button(tokenCopied ? "Copied" : "Copy Token") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(printed, forType: .string)
                    tokenCopied = true
                }
                Text("Filled in below. Valid for one year; keep it secret.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .controlSize(.small)
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 6))
    }

    /// The sign-in link Claude Code printed, for when the browser did not open by itself.
    private func link(_ url: URL) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(url.absoluteString)
                .font(.caption.monospaced()).textSelection(.enabled)
                .lineLimit(1).truncationMode(.middle)
            HStack {
                Button("Open in Browser") { NSWorkspace.shared.open(url) }
                Button(copied ? "Copied" : "Copy Link") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(url.absoluteString, forType: .string)
                    copied = true
                }
            }
            .controlSize(.small)
        }
    }

    /// The screen without its trailing blank rows, so the newest line sits at the bottom of the
    /// view instead of above empty space the cursor left below it.
    static func shown(_ text: String) -> String {
        let trimmed = text.replacingOccurrences(of: #"\s+$"#, with: "", options: .regularExpression)
        return trimmed.isEmpty ? "Starting…" : trimmed
    }

    /// The run's screen as a terminal shows it: lines are not wrapped, so it scrolls sideways.
    private func output(_ session: LoginSession) -> some View {
        ScrollViewReader { proxy in
            ScrollView([.vertical, .horizontal]) {
                Text(Self.shown(session.transcript.text))
                    .font(.caption.monospaced()).textSelection(.enabled)
                    .fixedSize()
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .id("end")
            }
            .frame(height: 150)
            .padding(6)
            .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 6))
            .onChange(of: session.transcript.text) { proxy.scrollTo("end", anchor: .bottomLeading) }
        }
    }

    private var claudeMissing: ClaudeSetup.Problem? {
        store.claudeSetup?.problems.first { $0.kind == .claudeMissing }
    }

    private func start() {
        guard session == nil, startError == nil else { return }
        let run = LoginSession(title: "Setup token", identityKey: nil)
        do {
            // `env` finds `claude` on the app's search paths (CSwapCLI.environment).
            try run.start(executable: URL(fileURLWithPath: "/usr/bin/env"), arguments: ["claude", "setup-token"])
            session = run
        } catch {
            startError = "Couldn't start claude setup-token: \(error.localizedDescription)"
        }
    }

    /// A code (or, for Retry, an empty line: Return alone) typed into the run.
    private func send(line raw: String) {
        let line = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let session else { return }
        guard session.send(line) else {
            sendNote = "claude setup-token is no longer running. Close this sheet and open it again to start over."
            return
        }
        code = ""
        sendNote = line.isEmpty ? "Starting a new sign-in…" : "Code sent. Waiting for Claude Code…"
    }
}
