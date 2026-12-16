import Darwin
import Foundation
import HaryXCore
import Observation

/// One `haryx ai login` run, or a tool install, in the background on a pseudo-terminal the app owns.
///
/// Claude Code's sign-in expects a terminal (it reads a pasted code from it), so the CLI gets a
/// pty instead of pipes: its output is shown in the sign-in window, and whatever the person types
/// or pastes there is written back to it.
@MainActor @Observable
final class LoginSession: Identifiable {
    enum State: Equatable {
        case running
        case succeeded(String)
        case failed(String)
        case cancelled

        var isRunning: Bool { self == .running }
    }

    /// What the run is for: a sign-in, or installing a tool (its window then says so).
    enum Kind: Equatable {
        case signIn
        case install(ToolInstall)
        /// `haryx ai --provider antigravity login N --until-signed-in`: agy's own Google sign-in.
        case antigravitySignIn
        /// `haryx ai --provider grok|copilot|zed|kiro add`: the tool's own sign-in (`SwapProviders`).
        case swapSignIn(String)
    }

    /// The pause between a typed line and its Return. Claude Code reads a long burst of input (a
    /// pasted sign-in code is ~90 characters) as a paste, and a Return inside a paste does not
    /// submit; sent on its own after the text, it is a key press and does.
    static let enterDelay: TimeInterval = 0.25

    private static let columns = UInt16(LoginTranscript.columns)
    private static let rows = UInt16(LoginTranscript.rows)

    let id = UUID()
    let title: String
    let kind: Kind
    /// The tool this run installs; `nil` for a sign-in.
    var install: ToolInstall? {
        if case .install(let tool) = kind { tool } else { nil }
    }
    /// The account being signed in again (`Account.identityKey`); `nil` for a new account.
    let identityKey: String?
    private(set) var transcript = LoginTranscript()
    private(set) var state = State.running
    var onFinish: ((LoginSession) -> Void)?

    @ObservationIgnored private var process: Process?
    @ObservationIgnored private var masterFD: Int32 = -1
    @ObservationIgnored private var reader: DispatchSourceRead?
    @ObservationIgnored private var pickedGoogleSignIn = false

    init(title: String, identityKey: String?, kind: Kind = .signIn) {
        self.title = title
        self.identityKey = identityKey
        self.kind = kind
    }

    func start(executable: URL, arguments: [String]) throws {
        var master: Int32 = -1, slave: Int32 = -1
        var size = winsize(ws_row: Self.rows, ws_col: Self.columns, ws_xpixel: 0, ws_ypixel: 0)
        guard openpty(&master, &slave, nil, nil, &size) == 0 else {
            throw CLIError.failed(command: "login", message: "Could not open a terminal for the run: \(String(cString: strerror(errno)))")
        }
        let slaveHandle = FileHandle(fileDescriptor: slave, closeOnDealloc: true)
        let process = Process()
        process.executableURL = executable
        process.arguments = arguments
        var env = CSwapCLI.environment
        env["TERM"] = "xterm-256color"
        process.environment = env
        process.standardInput = slaveHandle
        process.standardOutput = slaveHandle
        process.standardError = slaveHandle
        process.terminationHandler = { [weak self] proc in
            let status = proc.terminationStatus
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.processExited(status) } }
        }
        do {
            try process.run()
        } catch {
            close(master)
            throw CLIError.failed(command: "login", message: error.localizedDescription)
        }
        try? slaveHandle.close() // the child holds its own copy; EOF on the master then means it exited
        self.process = process
        masterFD = master
        startReading(master)
    }

    /// Type a line into the run (a pasted code, a y/n answer, or an empty line for Return alone),
    /// as Return would send it. False when the run has ended or the write failed.
    /// The text goes now and its Return after `enterDelay`, as its own key press.
    @discardableResult
    func send(_ line: String) -> Bool {
        guard state.isRunning, masterFD >= 0 else { return false }
        let text = line.trimmingCharacters(in: .newlines)
        guard text.isEmpty || writeAll(text) else { return false }
        if text.isEmpty { return writeAll("\r") }
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.enterDelay) { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.state.isRunning, self.masterFD >= 0 else { return }
                _ = self.writeAll("\r")
            }
        }
        return true
    }

    private func writeAll(_ string: String) -> Bool {
        let bytes = Array(string.utf8)
        let written = bytes.withUnsafeBufferPointer { write(masterFD, $0.baseAddress, $0.count) }
        return written == bytes.count
    }

    func cancel() {
        guard state.isRunning else { return }
        state = .cancelled
        guard let process, process.isRunning else { return }
        // `Process` starts the child in a process group of its own. Signal the whole group, so
        // the `claude` that `haryx` (or the setup-token run) started ends too, not only its parent.
        let pid = process.processIdentifier
        if getpgid(pid) != pid || kill(-pid, SIGTERM) != 0 {
            process.terminate()
        }
    }

    private func received(_ chunk: String) {
        transcript.append(chunk)
        // agy first asks how to sign in; Google sign-in is its first choice, so press Return once.
        if kind == .antigravitySignIn, !pickedGoogleSignIn, transcript.text.contains("Select login method") {
            pickedGoogleSignIn = true
            send("")
        }
    }

    private func startReading(_ fd: Int32) {
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        source.setEventHandler { [weak self] in
            var buffer = [UInt8](repeating: 0, count: 4096)
            let n = read(fd, &buffer, buffer.count)
            guard n > 0 else { source.cancel(); return } // EOF/EIO: the child closed the terminal
            let chunk = String(decoding: buffer[..<n], as: UTF8.self)
            MainActor.assumeIsolated { self?.received(chunk) }
        }
        source.setCancelHandler { close(fd) }
        source.resume()
        reader = source
    }

    private func processExited(_ status: Int32) {
        // Let the last output drain before judging it.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            MainActor.assumeIsolated { self?.finish(status) }
        }
    }

    private func finish(_ status: Int32) {
        reader?.cancel()
        reader = nil
        masterFD = -1
        if state.isRunning {
            switch kind {
            case .signIn, .antigravitySignIn, .swapSignIn:
                state = status == 0
                    ? .succeeded(transcript.successMessage ?? "Nothing was changed.")
                    : .failed(transcript.failureMessage)
            case .install(let tool):
                state = status == 0 ? .succeeded(tool.succeeded) : .failed(tool.failed(exitCode: status))
            }
        }
        onFinish?(self)
    }
}
