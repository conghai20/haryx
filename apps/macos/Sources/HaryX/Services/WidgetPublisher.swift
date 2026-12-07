import Foundation
import HaryXCore
import OSLog
import WidgetKit

/// Writes the widget's snapshot after a Claude or Codex accounts fetch and asks WidgetKit to redraw, only when it changed.
@MainActor
final class WidgetPublisher {
    private let log = Logger(subsystem: "dev.haryx.app", category: "widget")
    private var last: Data?
    private var claude: [Account] = []
    private var codex: [Codex.Account] = []

    /// After a Claude accounts fetch.
    func publish(_ accounts: [Account]) {
        claude = accounts
        write()
    }

    /// After a Codex list: its active account fills in when no Claude account is active.
    func publish(codex accounts: [Codex.Account]) {
        codex = accounts
        write()
    }

    private func write() {
        do {
            let data = try WidgetSnapshot(accounts: claude, codex: codex).encoded()
            guard data != last else { return }
            let url = URL(fileURLWithPath: WidgetSnapshot.path(home: CSwapCLI.home))
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try data.write(to: url, options: .atomic)
            last = data
            WidgetCenter.shared.reloadAllTimelines()
        } catch {
            log.error("Widget snapshot not written: \(error.localizedDescription)")
        }
    }
}
