import HaryXCore
import AppKit
import Foundation
import UserNotifications
import os

/// Posts deduplicated user notifications. The first snapshot after launch only seeds the
/// dedupe set, so restarting the app doesn't replay every standing condition.
@MainActor
final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    private var fired: Set<String> = []
    /// Each source (Claude's list, Codex's list) seeds its own keys on its first snapshot.
    private var seeded: Set<NotificationRules.Scope> = []
    private let log = Logger(subsystem: "dev.haryx.app", category: "notify")

    /// UNUserNotificationCenter crashes outside an app bundle (e.g. `swift run`).
    private var center: UNUserNotificationCenter? {
        Bundle.main.bundleIdentifier == nil ? nil : UNUserNotificationCenter.current()
    }

    func requestAuthorization() {
        guard let center else { return }
        center.delegate = self
        center.requestAuthorization(options: [.alert, .sound]) { [log] granted, error in
            if let error { log.error("Notification auth failed: \(error.localizedDescription)") }
            else if !granted { log.notice("Notifications not granted") }
        }
    }

    enum Permission { case granted, denied, unavailable }

    /// Resolves the current permission, prompting the system dialog when the user hasn't decided yet.
    func ensurePermission() async -> Permission {
        guard let center else { return .unavailable }
        center.delegate = self
        switch await center.notificationSettings().authorizationStatus {
        case .authorized, .provisional, .ephemeral:
            return .granted
        case .notDetermined:
            do {
                return try await center.requestAuthorization(options: [.alert, .sound]) ? .granted : .denied
            } catch {
                log.error("Notification auth failed: \(error.localizedDescription)")
                return .denied
            }
        case .denied:
            return .denied
        @unknown default:
            return .denied
        }
    }

    /// Deep-links to this app's page in System Settings › Notifications.
    static func openSystemSettings() {
        let id = Bundle.main.bundleIdentifier.map { "?id=\($0)" } ?? ""
        guard let url = URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension\(id)") else { return }
        NSWorkspace.shared.open(url)
    }

    /// `notices` is one source's whole snapshot: only that source's time-less keys re-arm here.
    func handle(_ notices: [Notice], scope: NotificationRules.Scope = .claude) {
        guard seeded.contains(scope) else {
            fired.formUnion(notices.map(\.key))
            seeded.insert(scope)
            return
        }
        // Time-less keys (re-login, expired plan) re-arm once their condition clears.
        let current = Set(notices.map(\.key))
        fired = fired.filter { key in
            current.contains(key) || NotificationRules.scope(of: key) != scope
                || !NotificationRules.rearmingPrefixes.contains(where: key.hasPrefix)
        }
        for notice in notices where !fired.contains(notice.key) {
            fired.insert(notice.key)
            post(notice)
        }
    }

    /// `force` bypasses the per-category toggle (used by the test button).
    func post(_ notice: Notice, force: Bool = false) {
        guard force || Prefs.d.bool(forKey: Prefs.notifyKey(notice.category)), let center else { return }
        let content = UNMutableNotificationContent()
        content.title = notice.title
        content.body = notice.body
        content.sound = notice.category == .usage || notice.category == .login ? .default : nil
        content.threadIdentifier = notice.category.rawValue
        let request = UNNotificationRequest(identifier: notice.key, content: content, trigger: nil)
        center.add(request) { [log] error in
            if let error { log.error("Notification failed: \(error.localizedDescription)") }
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async
        -> UNNotificationPresentationOptions { [.banner, .sound, .list] }

    /// A click on a Second brain notice opens the dashboard on its page, on an update notice on
    /// About & Updates (Install, Restart); others just bring the app up.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let id = response.notification.request.identifier
        if id.hasPrefix("brain:") {
            await MainActor.run { DashboardRouter.shared.open(.secondBrain) }
        } else if id.hasPrefix("update:") {
            await MainActor.run { DashboardRouter.shared.open(.about) }
        }
    }
}
