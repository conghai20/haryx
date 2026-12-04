import Foundation

/// `haryx ai --provider gemini … --json` (contract: `packages/contracts/haryx/gemini-list.json`).
/// Gemini CLI accounts are API keys and Vertex AI projects; the JSON never carries a key.
public enum Gemini {
    public struct Vertex: Decodable, Equatable, Sendable {
        public let project: String
        public let location: String
    }

    public struct Account: Decodable, Equatable, Sendable, Identifiable {
        public let num: Int
        public let alias: String?
        public let credential: String
        /// The stored key's last four characters; nil when none is stored (Vertex on ADC).
        public let keyHint: String?
        public let vertex: Vertex?
        public let active: Bool
        public var id: Int { num }

        public var displayName: String { alias ?? "Account \(num)" }

        /// "API key …1234", or "Vertex my-proj (us-central1)" with ", key …abcd" when a key is stored.
        public var kind: String {
            let key = keyHint.map { "key …\($0)" }
            guard let vertex else { return "API " + (key ?? "key") }
            let base = "Vertex \(vertex.project) (\(vertex.location))"
            return key.map { "\(base), \($0)" } ?? base
        }
    }

    public struct List: Decodable, Equatable, Sendable {
        public let active: Int?
        public let accounts: [Account]
    }

    /// The envelope every mutating command prints. `warnings` (from `switch`) are worth showing.
    public struct Outcome: Decodable, Equatable, Sendable {
        public let ok: Bool
        public let account: Account?
        public let warnings: [String]
    }

    public struct Doctor: Decodable, Equatable, Sendable {
        public let installed: Bool
        public let path: String?
        public let version: String?
        public let supported: Bool
        public let minVersion: String
        public let install: String
        public let accounts: Int

        /// What is wrong with the installed Gemini CLI, or nil when it is ready.
        public var problem: String? {
            if !installed { return "Gemini CLI is not installed." }
            if !supported { return "Gemini CLI \(version ?? "") is older than \(minVersion), the oldest HaryX supports." }
            return nil
        }
    }

    public static func decode<T: Decodable>(_ type: T.Type, _ data: Data) throws -> T {
        try JSONDecoder().decode(T.self, from: data)
    }
}
