import Foundation

/// Whether a Claude Code session waits on the user, read from the record Claude Code keeps for each
/// running session (`<config dir>/sessions/<pid>.json`: `status`, `waitingFor`). The same rule as the
/// Windows app (`rules.rs` `waiting_reason`).
public enum SessionWaiting {
    /// The record's path: the session's `CLAUDE_CONFIG_DIR`, else `~/.claude`.
    public static func recordPath(pid: Int32, configDir: String?, home: String) -> String {
        let dir = configDir.flatMap { $0.isEmpty ? nil : $0 } ?? (home as NSString).appendingPathComponent(".claude")
        return ((dir as NSString).appendingPathComponent("sessions") as NSString).appendingPathComponent("\(pid).json")
    }

    /// What the session waits on the user for, in words, or nil when it isn't waiting on them.
    /// A plain "dialog open" (the user is already in it) doesn't count.
    public static func reason(status: String?, waitingFor: String?) -> String? {
        switch waitingFor {
        case "dialog open": nil
        case "permission prompt": "asks for permission"
        case "input needed": "needs your input"
        case "sandbox request": "asks for network access"
        case "worker request": "a worker asks for approval"
        case "goal proposal": "proposes a goal"
        case .some: "is waiting for you"
        case nil: status == "waiting" ? "is waiting for you" : nil
        }
    }

    /// The reason read from a session record's JSON, or nil.
    public static func reason(record data: Data) -> String? {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return reason(status: obj["status"] as? String, waitingFor: obj["waitingFor"] as? String)
    }

    /// "Claude needs you" for a session that started waiting since the last scan.
    public static func notice(pid: Int32, startedAt: Date, who: String, reason: String, folder: String) -> Notice {
        Notice(key: "waiting:\(pid):\(startedAt.timeIntervalSince1970)", category: .session,
               title: "Claude needs you", body: "\(who) \(reason)\(folder.isEmpty ? "" : " · \(folder)")")
    }
}
