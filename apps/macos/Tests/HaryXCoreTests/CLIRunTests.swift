import Foundation
import Testing
@testable import HaryXCore

/// A stand-in CLI: a shell script that prints, then leaves a background process holding its stdout.
private func script(_ body: String) throws -> CSwapCLI {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent("haryx-run-\(UUID().uuidString).sh")
    try "#!/bin/sh\n\(body)\n".write(to: url, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: url.path)
    return CSwapCLI(executable: url)
}

@Test func aBackgroundProcessHoldingThePipeDoesNotHoldTheRead() async throws {
    let cli = try script("echo done; sleep 30 &")
    let start = ContinuousClock.now
    let result = try await cli.run([])
    #expect(result.status == 0)
    #expect(String(decoding: result.stdout, as: UTF8.self).contains("done"))
    #expect(ContinuousClock.now - start < .seconds(10))
}

@Test func aRunPastItsTimeoutIsStopped() async throws {
    let cli = try script("sleep 30")
    let start = ContinuousClock.now
    await #expect(throws: CLIError.self) { try await cli.run([], timeout: .seconds(1)) }
    #expect(ContinuousClock.now - start < .seconds(10))
}
