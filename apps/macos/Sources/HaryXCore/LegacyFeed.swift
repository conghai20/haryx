import Foundation

/// A `haryx` older than `ai accounts`: what its per-provider commands print (`ai --provider X list
/// --json`, and Antigravity's `usage --json`), in the feed's shape, so the AI pages draw it the same.
/// Each account's `extras` is the list's own account object, so the stores decode it as from the feed.
/// The Windows app's `legacyFeed` (feed.ts) does the same.
public enum LegacyFeed {
    /// The stdout of each provider's commands; nil for a provider that was not read (left out) or whose
    /// list failed (`failed`: its error, by provider id, read as a provider with that error and no accounts).
    public struct Parts: Sendable {
        public var gemini: Data?
        public var antigravity: Data?
        public var antigravityUsage: Data?
        public var codex: Data?
        public var failed: [String: String]

        public init(gemini: Data? = nil, antigravity: Data? = nil, antigravityUsage: Data? = nil, codex: Data? = nil,
                    failed: [String: String] = [:]) {
            self.gemini = gemini; self.antigravity = antigravity
            self.antigravityUsage = antigravityUsage; self.codex = codex; self.failed = failed
        }
    }

    public static func payload(_ parts: Parts) throws -> Feed.Payload {
        var providers: [JSONValue] = []
        var accounts: [JSONValue] = []
        if let data = parts.gemini {
            let list = try decode(data)
            providers.append(provider("gemini", active: list["active"], supports: ["switch"]))
            accounts += rows(list).map { account("gemini", $0) }
        }
        if let data = parts.antigravity {
            let list = try decode(data)
            let on = list["autoSwitch"] ?? .bool(false)
            providers.append(provider("antigravity", supports: ["autoSwitch"],
                                      autoSwitch: .object(["on": on, "threshold": .null])))
            let usage = try parts.antigravityUsage.map(decode)?["accounts"]?.array ?? []
            accounts += rows(list).map { a in
                let mine = usage.first { $0["num"] == a["num"] }
                return account("antigravity", a, windows: (mine?["quota"]?.array ?? []).map(quotaWindow),
                               usageError: mine?["error"] ?? .null)
            }
        }
        if let data = parts.codex {
            let list = try decode(data)
            providers.append(provider("codex", active: list["active"], supports: ["switch", "sessions", "autoSwitch"]))
            accounts += rows(list).map { a in
                let usage = a["usage"]
                let windows = [codexWindow("fiveHour", "5-hour", usage?["fiveHour"]),
                               codexWindow("sevenDay", "Week", usage?["sevenDay"])].compactMap { $0 }
                return account("codex", a, windows: windows)
            }
        }
        for (id, message) in parts.failed.sorted(by: { Feed.rank($0.key) < Feed.rank($1.key) }) {
            providers.append(.object(["id": .string(id), "error": .object(["message": .string(message)])]))
        }
        let envelope = JSONValue.object(["providers": .array(providers), "accounts": .array(accounts)])
        return try Feed.decode(JSONEncoder().encode(envelope))
    }

    private static func decode(_ data: Data) throws -> JSONValue {
        try JSONDecoder().decode(JSONValue.self, from: data)
    }

    private static func rows(_ list: JSONValue) -> [JSONValue] { list["accounts"]?.array ?? [] }

    private static func provider(_ id: String, active: JSONValue? = nil, supports: [String],
                                 autoSwitch: JSONValue = .null) -> JSONValue {
        .object(["id": .string(id), "active": active ?? .null, "autoSwitch": autoSwitch,
                 "supports": .object(Dictionary(uniqueKeysWithValues: supports.map { ($0, JSONValue.bool(true)) }))])
    }

    /// The feed's common fields from the list's own account, which rides along as `extras`.
    private static func account(_ provider: String, _ raw: JSONValue, windows: [JSONValue] = [],
                                usageError: JSONValue = .null) -> JSONValue {
        var o: [String: JSONValue] = ["provider": .string(provider), "windows": .array(windows),
                                      "usageError": usageError, "extras": raw]
        for key in ["num", "alias", "email", "plan", "credential", "keyHint", "active", "signedIn"] {
            if let v = raw[key], v != .null { o[key] = v }
        }
        let num = raw["num"]?.number.map { String(Int($0)) } ?? "?"
        let label = raw["alias"]?.string ?? raw["email"]?.string ?? raw["keyHint"]?.string.map { "Key …\($0)" }
        o["label"] = .string(label ?? "Account \(num)")
        return .object(o)
    }

    /// Codex's `{utilization, resetsAt, …}` as a feed window; nil without a reading.
    private static func codexWindow(_ kind: String, _ label: String, _ w: JSONValue?) -> JSONValue? {
        guard let w, let pct = w["utilization"], pct != .null else { return nil }
        var o: [String: JSONValue] = ["kind": .string(kind), "label": .string(label), "pct": pct]
        for key in ["resetsAt", "expectedPct", "projectedExhaustionAt", "willLastToReset"] { o[key] = w[key] ?? .null }
        return .object(o)
    }

    /// Antigravity's `{group, window, remainingFraction, resetTime}` as a feed window, in % used.
    private static func quotaWindow(_ q: JSONValue) -> JSONValue {
        let window = q["window"]?.string ?? ""
        let group = q["group"]?.string ?? "Models"
        let kind = window == "5h" ? "fiveHour" : window == "weekly" ? "sevenDay" : "other"
        let span = kind == "fiveHour" ? "5-hour" : kind == "sevenDay" ? "Week" : window
        let left = min(max(q["remainingFraction"]?.number ?? 0, 0), 1)
        return .object(["kind": .string(kind), "label": .string("\(group) · \(span)"), "group": .string(group),
                        "pct": .number(((1 - left) * 1000).rounded() / 10), "resetsAt": q["resetTime"] ?? .null])
    }
}
