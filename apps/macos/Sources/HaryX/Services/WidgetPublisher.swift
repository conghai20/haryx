import Foundation
import HaryXCore
import OSLog
import WidgetKit

/// Writes the widget's snapshot after an accounts fetch and asks WidgetKit to redraw, only when it changed.
@MainActor
final class WidgetPublisher {
    private let log = Logger(subsystem: "dev.haryx.app", category: "widget")
    private var last: Data?

    func publish(_ accounts: [Account]) {
        do {
            let data = try WidgetSnapshot(accounts: accounts).encoded()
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
