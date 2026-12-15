import Foundation

/// `haryx brain auth --list --json` (`packages/contracts/haryx/brain-auth-list.json`): the GitHub
/// sign-ins this Mac has, for choosing which one git uses.
public struct BrainSignIns: Decodable, Sendable, Equatable {
    public struct Way: Decodable, Sendable, Equatable, Identifiable {
        /// `wecoap`, `gh` or `token`.
        public let way: String
        public let available: Bool
        /// The GitHub account; nil when not available or GitHub turned it down.
        public let login: String?
        public let error: String?
        public var id: String { way }
    }

    /// The way picked with `brain auth --use`, or `auto`.
    public let chosen: String
    public let ways: [Way]

    /// The ways git can use here, in the CLI's order.
    public var available: [Way] { ways.filter(\.available) }
}

/// `haryx brain repos --json` (`packages/contracts/haryx/brain-repos.json`): the private repositories
/// the sign-in git uses can reach, most recently updated first.
public struct BrainRepos: Decodable, Sendable, Equatable {
    public struct Repo: Decodable, Sendable, Equatable, Identifiable {
        /// `owner/name`.
        public let name: String
        public let url: String
        public var id: String { name }
    }

    public let auth: String
    public let repos: [Repo]
}

extension Brain {
    /// One sign-in in the picker: "GitHub CLI (gh) · octocat". Same words as Windows.
    public static func signInLabel(_ way: BrainSignIns.Way) -> String {
        guard let login = way.login else { return authLabel(way.way) }
        return "\(authLabel(way.way)) · \(login)"
    }

    /// The picker's caption under the sign-in, when GitHub turned the chosen one down.
    public static func signInProblem(_ list: BrainSignIns, current: String) -> String? {
        list.ways.first { $0.way == current }?.error
    }
}
