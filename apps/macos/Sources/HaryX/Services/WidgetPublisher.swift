import Foundation
import HaryXCore
import OSLog
import WidgetKit

/// Writes the widget's snapshot after a Claude, Codex, Grok or Copilot accounts fetch and asks WidgetKit to redraw, only when it changed.
@MainActor
final class WidgetPublisher {
    private let log = Logger(subsystem: "dev.haryx.app", category: "widget")
    private var last: Data?
    private var claude: [Account] = []
    private var codex: [Codex.Account] = []
    private var others: [String: [Feed.Account]] = [:]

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

    /// After a feed read of Grok or Copilot: its account in use gets a row.
    func publish(provider: String, accounts: [Feed.Account]) {
        others[provider] = accounts
        write()
    }

    private func write() {
        do {
            let data = try WidgetSnapshot(accounts: claude, codex: codex, others: others.values.flatMap { $0 }).encoded()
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
