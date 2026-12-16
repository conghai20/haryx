import Foundation
import Synchronization

public enum CLIError: LocalizedError, Sendable {
    case notFound
    case failed(command: String, message: String)
    case decode(command: String, message: String)

    public var errorDescription: String? {
        switch self {
        case .notFound: "haryx not found (cswap works too). Install it with `brew install haryx` or `cargo install haryx`, or set its path in Preferences."
        case .failed(_, let message): message
        case .decode(let command, let message): "Unexpected output from `\(CSwapCLI.selectedFlavor.rawValue) \(command)`: \(message)"
        }
    }
}

public struct CLIResult: Sendable {
    public let status: Int32
    public let stdout: Data
    public let stderr: String
    public var text: String { String(decoding: stdout, as: UTF8.self) }
}

/// Which command-line backend the app drives. `haryx` is the drop-in Rust port of `cswap`
/// (same commands, flags and JSON), but each keeps its own store.
public enum CLIFlavor: String, Sendable, CaseIterable {
    case haryx, cswap

    /// The backend's data folder: haryx honours `HARYX_HOME`, else `~/Library/Application Support/HaryX`.
    public var storeRoot: String {
        switch self {
        case .haryx:
            if let custom = ProcessInfo.processInfo.environment["HARYX_HOME"], !custom.isEmpty {
                return (custom as NSString).expandingTildeInPath
            }
            return CSwapCLI.home + "/Library/Application Support/HaryX"
        case .cswap:
            return CSwapCLI.home + "/.claude-swap-backup"
        }
    }

    public var logFileName: String { self == .haryx ? "haryx.log" : "claude-swap.log" }

    /// Identify a backend by its executable name (`cswap*` is cswap; anything else is haryx).
    public static func of(_ executable: URL) -> CLIFlavor {
        executable.lastPathComponent.lowercased().hasPrefix("cswap") ? .cswap : .haryx
    }
}

/// Thin async wrapper over the `haryx` (or legacy `cswap`) executable. Arguments go straight to
/// `Process` (never through a shell), and secrets are passed on stdin.
public struct CSwapCLI: Sendable {
    public let executable: URL

    public init(executable: URL) {
        self.executable = executable
        Self.selected.withLock { $0 = CLIFlavor.of(executable) }
    }

    public var flavor: CLIFlavor { CLIFlavor.of(executable) }

    public static let home = FileManager.default.homeDirectoryForCurrentUser.path

    private static let selected = Mutex<CLIFlavor>(.haryx)

    /// The flavor of the most recently located backend (haryx until one is found).
    public static var selectedFlavor: CLIFlavor { selected.withLock { $0 } }

    /// The selected backend's data folder (sequence.json, mappings.json, sessions/, the log).
    public static var backupRoot: String { selectedFlavor.storeRoot }

    /// The haryx bundled in the app (`Contents/Resources/bin`, the DMG build's) first: it ships and
    /// updates with the app, so the app never runs an older copy that lacks what it calls (a
    /// Homebrew haryx a release behind left Live usage stuck). Then, for builds without one (GUI
    /// apps get a bare PATH), where uv/pipx/brew/cargo install tools. Another copy is the override.
    public static let searchPaths = (Bundle.main.resourceURL.map { [$0.appendingPathComponent("bin").path] } ?? []) + [
        home + "/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", home + "/.cargo/bin", "/usr/bin",
    ]

    /// The override when given; else `haryx` on any search path, then `cswap` as a fallback.
    public static func locate(override: String?, searchPaths: [String] = searchPaths) -> URL? {
        let fm = FileManager.default
        if let override, !override.isEmpty {
            let path = (override as NSString).expandingTildeInPath
            return fm.isExecutableFile(atPath: path) ? URL(fileURLWithPath: path) : nil
        }
        let candidates = CLIFlavor.allCases.flatMap { flavor in searchPaths.map { $0 + "/" + flavor.rawValue } }
        return candidates.first(where: fm.isExecutableFile(atPath:)).map(URL.init(fileURLWithPath:))
    }

    public static var environment: [String: String] {
        var env = ProcessInfo.processInfo.environment
        let existing = env["PATH"].map { [$0] } ?? []
        let shell = loginShellPath.map { [$0] } ?? []
        env["PATH"] = (searchPaths + shell + existing).joined(separator: ":")
        env["NO_COLOR"] = "1"
        env["TERM"] = "dumb"
        return env
    }

    /// Runs the CLI to completion. `stdin` answers y/N prompts or carries a token; when nil,
    /// stdin is /dev/null so a prompt can never hang the app. With a `timeout` the child is
    /// stopped once it runs that long, and the call throws.
    ///
    /// Output is read until the CLI exits, not until its pipes close: a process it starts in the
    /// background (a token refresher, a provider's helper) can hold the pipes open for good, which
    /// used to leave the read, and its spinner, running forever.
    ///
    /// With `cancellable`, cancelling the awaiting task ends the CLI. Off by default: a command
    /// that changes things (a switch, a sync) must never be stopped halfway because a view's task
    /// went away.
    public func run(_ args: [String], stdin: String? = nil, env extra: [String: String] = [:],
                    timeout: Duration? = nil, cancellable: Bool = false) async throws -> CLIResult {
        let process = Process()
        process.executableURL = executable
        process.arguments = args
        process.environment = Self.environment.merging(extra) { _, new in new }
        let out = Pipe(), err = Pipe()
        process.standardOutput = out
        process.standardError = err
        let input = stdin.map { _ in Pipe() }
        process.standardInput = input ?? FileHandle.nullDevice
        let command = args.joined(separator: " ")

        let stopper = ProcessStopper(process)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async {
                let outBox = PipeReader(out.fileHandleForReading), errBox = PipeReader(err.fileHandleForReading)
                do {
                    try process.run()
                } catch {
                    outBox.stop(); errBox.stop()
                    cont.resume(throwing: CLIError.failed(command: command, message: error.localizedDescription))
                    return
                }
                stopper.started()
                if let input, let stdin {
                    // The CLI may exit before reading (e.g. refuses up front): EPIPE must not crash us.
                    try? input.fileHandleForWriting.write(contentsOf: Data(stdin.utf8))
                    try? input.fileHandleForWriting.close()
                }
                let timedOut = TimeoutFlag()
                if let timeout {
                    let secs = Double(timeout.components.seconds) + Double(timeout.components.attoseconds) / 1e18
                    DispatchQueue.global().asyncAfter(deadline: .now() + secs) {
                        guard process.isRunning else { return }
                        timedOut.set()
                        process.terminate()
                    }
                }
                process.waitUntilExit()
                // The rest of its output, for a moment: past that a pipe still open belongs to a
                // background process, not to the CLI's answer.
                let grace = DispatchTime.now() + Self.pipeGrace
                let outData = outBox.finish(grace: grace)
                let errData = errBox.finish(grace: grace)
                if timedOut.isSet {
                    cont.resume(throwing: CLIError.failed(command: command, message: "Timed out after \(timeout.map { "\($0.components.seconds)" } ?? "?") seconds"))
                    return
                }
                cont.resume(returning: CLIResult(status: process.terminationStatus, stdout: outData,
                                                 stderr: String(decoding: errData, as: UTF8.self)))
            }
            }
        } onCancel: { if cancellable { stopper.stop() } }
    }

    /// How long after the CLI exits its pipes may still deliver output.
    static let pipeGrace: DispatchTimeInterval = .seconds(2)

    /// Runs and throws on non-zero exit, with the CLI's own error line as the message.
    @discardableResult
    public func checked(_ args: [String], stdin: String? = nil, env: [String: String] = [:]) async throws -> String {
        let result = try await run(args, stdin: stdin, env: env)
        guard result.status == 0 else {
            throw CLIError.failed(command: args.joined(separator: " "), message: Self.errorMessage(result))
        }
        return result.text
    }

    public func json<T: Decodable>(_ type: T.Type, _ args: [String], decoder: JSONDecoder = CSwapJSON.decoder,
                                   env: [String: String] = [:]) async throws -> T {
        let result = try await run(args, env: env)
        do {
            return try decoder.decode(T.self, from: result.stdout)
        } catch {
            if result.status != 0 { throw CLIError.failed(command: args.joined(separator: " "), message: Self.errorMessage(result)) }
            throw CLIError.decode(command: args.joined(separator: " "), message: String(describing: error))
        }
    }

    /// Prefers the JSON error envelope, then the last `Error:` line on stderr.
    public static func errorMessage(_ r: CLIResult) -> String {
        if let obj = try? JSONSerialization.jsonObject(with: r.stdout) as? [String: Any],
           let err = obj["error"] as? [String: Any], let msg = err["message"] as? String {
            return msg
        }
        let lines = (r.stderr + "\n" + r.text).split(separator: "\n").map(String.init)
        let error = lines.last(where: { $0.hasPrefix("Error:") }) ?? lines.last(where: { !$0.isEmpty })
        return error.map { $0.replacingOccurrences(of: "Error: ", with: "") } ?? "\(CSwapCLI.selectedFlavor.rawValue) exited with status \(r.status)"
    }
}

private final class DataBox: @unchecked Sendable {
    var data = Data()
}

/// Ends the CLI when the awaiting task is cancelled, also when that happens before it started.
private final class ProcessStopper: @unchecked Sendable {
    private let lock = NSLock()
    private let process: Process
    private var isStopped = false
    private var isStarted = false
    init(_ process: Process) { self.process = process }
    func stop() {
        lock.withLock {
            isStopped = true
            if isStarted, process.isRunning { process.terminate() }
        }
    }
    /// Called right after `process.run()`.
    func started() {
        lock.withLock {
            isStarted = true
            if isStopped, process.isRunning { process.terminate() }
        }
    }
}

private final class TimeoutFlag: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    func set() { lock.withLock { value = true } }
    var isSet: Bool { lock.withLock { value } }
}

/// Reads a pipe as data arrives, so the reader can stop at a deadline instead of waiting for the
/// pipe's last writer (which may be a background process) to close it.
private final class PipeReader: @unchecked Sendable {
    private let handle: FileHandle
    private let lock = NSLock()
    private var data = Data()
    private let done = DispatchSemaphore(value: 0)

    init(_ handle: FileHandle) {
        self.handle = handle
        handle.readabilityHandler = { [weak self] h in
            guard let self else { return }
            let chunk = h.availableData
            if chunk.isEmpty {
                h.readabilityHandler = nil
                self.done.signal()
            } else {
                self.lock.withLock { self.data.append(chunk) }
            }
        }
    }

    /// Stops reading (the child never started).
    func stop() { handle.readabilityHandler = nil }

    /// Waits for end of file until `grace`, then returns what was read.
    func finish(grace: DispatchTime) -> Data {
        if done.wait(timeout: grace) == .timedOut { handle.readabilityHandler = nil }
        return lock.withLock { data }
    }
}
