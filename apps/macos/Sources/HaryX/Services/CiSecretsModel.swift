import Foundation
import HaryXCore
import Observation

/// CI secrets through `haryx ai ci …`: the GitHub Actions secrets and GitLab CI/CD variables kept on
/// the token account with the most quota left. The CLI pushes with the user's `gh` or `glab`; the app
/// never sees a token. The app's own refresh calls `keep()`, which syncs at most every five minutes
/// and only when there are targets.
@MainActor @Observable
final class CiSecretsModel {
    /// nil before the first read, and on a cswap backend.
    private(set) var status: CiStatus?
    /// Why the status could not be read (an older haryx without `ai ci`); nil after a good read.
    private(set) var loadError: String?
    /// The action running now ("Syncing", "Adding"…); one at a time.
    private(set) var working: String?
    /// Why the last sync could not run at all (not a failed push, which is a result); nil after one ran.
    private(set) var syncError: String?

    @ObservationIgnored var cliProvider: () -> CSwapCLI? = { nil }
    @ObservationIgnored var notify: (Notice) -> Void = { _ in }
    @ObservationIgnored var flash: (String, Bool) -> Void = { _, _ in }
    @ObservationIgnored private var lastAutoSync: Date?
    private var cli: CSwapCLI? { cliProvider().flatMap { $0.flavor == .haryx ? $0 : nil } }

    var targets: [CiTarget] { status?.targets ?? [] }

    // MARK: reading

    func reload() async {
        guard let cli else { status = nil; loadError = nil; return }
        do {
            status = try await cli.json(CiStatus.self, ["ai", "ci", "status", "--json"])
            loadError = nil
        } catch {
            loadError = error.localizedDescription
        }
    }

    /// The periodic keeping: one `ai ci sync` when due. A moved secret posts a notice; a failure only
    /// shows on the page, so a broken repository never repeats a notification every five minutes.
    func keep(now: Date = Date()) async {
        guard working == nil, cli != nil, CiKeeping.syncDue(status: status, lastSync: lastAutoSync, now: now) else { return }
        lastAutoSync = now
        guard let report = await runSync(["ai", "ci", "sync", "--json"], quiet: true) else { return }
        CiKeeping.notices(report, now: now).forEach(notify)
    }

    // MARK: actions

    /// "Sync Now" on one target, or "Sync All" with nil. `force` pushes even when nothing changed.
    func sync(_ target: CiTarget?, force: Bool = false) async {
        var args = ["ai", "ci", "sync"]
        if let target { args.append(target.id) }
        if force { args.append("--force") }
        guard let report = await runSync(args + ["--json"], quiet: false) else { return }
        flash(report.summary, !report.failures.isEmpty)
    }

    /// Saves the target and pushes it now. Returns an error to show by the form, nil when added; a
    /// failed first push still adds the target, with its error on its row.
    func add(_ args: [String]) async -> String? {
        guard let cli else { return CLIError.notFound.localizedDescription }
        guard working == nil else { return "Wait for \(working ?? "the last action") to finish." }
        working = "Adding"
        defer { working = nil }
        do {
            let report = try await cli.json(CiSyncReport.self, args)
            await reload()
            if let failure = report.failures.first {
                flash("Added \(report.added ?? failure.target), but the push failed: \(failure.error ?? "unknown error")", true)
            } else {
                flash("Added \(report.added ?? "the secret")", false)
            }
            return nil
        } catch {
            return error.localizedDescription
        }
    }

    func remove(_ target: CiTarget, deleteSecret: Bool) async {
        guard let cli, working == nil else { return }
        working = "Removing"
        defer { working = nil }
        let args = ["ai", "ci", "remove", target.id] + (deleteSecret ? ["--delete-secret"] : []) + ["--json"]
        do {
            let result = try await cli.json(CiRemoveResult.self, args)
            let host = target.forge.name
            flash(result.secretDeleted ? "Removed \(target.repo) and deleted its secret on \(host)"
                                       : "Removed \(target.repo); the secret stays on \(host)", false)
        } catch {
            flash(error.localizedDescription, true)
        }
        await reload()
    }

    // MARK: running

    /// Runs a sync and re-reads the status. `cli.json` decodes the report even when the CLI exits 1
    /// for a failed push, so failures arrive as results; only a CLI that could not run throws.
    /// `quiet` (the automatic sync) keeps an error on the page instead of the banner.
    private func runSync(_ args: [String], quiet: Bool) async -> CiSyncReport? {
        guard let cli, working == nil else { return nil }
        working = "Syncing"
        defer { working = nil }
        do {
            let report = try await cli.json(CiSyncReport.self, args)
            syncError = nil
            await reload()
            return report
        } catch {
            syncError = error.localizedDescription
            if !quiet { flash(error.localizedDescription, true) }
            return nil
        }
    }
}
