import HaryXCore
import SwiftUI

/// Saved profiles kept on the HaryX server (`haryx sync profile …`). Needs a signed-in, unlocked
/// HaryX account: the server's copies are sealed with the sync key. The Windows app's Profiles pane
/// has the same section, words and order.
@MainActor @Observable
final class ServerProfilesModel {
    /// nil until first read.
    var profiles: [ServerProfile]?
    var loading = false
    var error: String?
    /// A push, pull or remove is running.
    var working = false

    func reload(_ cli: CSwapCLI?) async {
        guard let cli else { return }
        loading = true
        defer { loading = false }
        switch await cli.reply(ServerProfileList.self, ServerProfiles.list()) {
        case .success(let list):
            profiles = list.profiles.sorted { $0.name < $1.name }
            error = nil
        case .failure(let f):
            error = f.message
        }
    }

    /// Runs a push, pull or remove, then reads the list again. Returns the error's words, or nil.
    func perform(_ args: [String], _ cli: CSwapCLI?) async -> String? {
        guard let cli else { return CLIError.notFound.localizedDescription }
        working = true
        defer { working = false }
        do {
            try await cli.checked(args)
        } catch {
            return error.localizedDescription
        }
        await reload(cli)
        return nil
    }
}

struct ServerProfilesSection: View {
    @Environment(AppStore.self) private var store
    let model: ServerProfilesModel
    /// Names of the profiles saved on this Mac: getting one of them replaces it.
    let saved: [String]
    /// A profile arrived from the server as a saved profile.
    let onGot: (String) async -> Void
    @State private var replacing: ServerProfile?
    @State private var removing: ServerProfile?

    var body: some View {
        let sync = store.accountSync
        Section {
            if sync.user == nil {
                Text("Sign in to HaryX to keep up to \(ServerProfiles.limit) saved profiles on the server and get them on another machine.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Button("Account & Sync…") { DashboardRouter.shared.section = .haryxAccount }
            } else if !sync.isUnlocked {
                Label("Unlock sync first. Profiles on the server are encrypted with your sync key.", systemImage: "lock.fill")
                    .fixedSize(horizontal: false, vertical: true)
                Button("Account & Sync…") { DashboardRouter.shared.section = .haryxAccount }
            } else if let error = model.error {
                Label(error, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
            } else if let list = model.profiles {
                if list.isEmpty {
                    Text("No profiles on the server yet. Pick a saved profile above and choose Upload to Sync.")
                        .foregroundStyle(.secondary)
                }
                ForEach(list) { row($0) }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        } header: {
            VStack(alignment: .leading, spacing: 2) {
                Text("On the server")
                Text(caption).font(.caption).fontWeight(.regular).foregroundStyle(.secondary)
            }
        }
        .task(id: sync.isUnlocked) { if sync.isUnlocked { await model.reload(sync.cli) } }
        .confirmationDialog("Replace saved profile '\(replacing?.name ?? "")'?",
                            isPresented: Binding(get: { replacing != nil }, set: { if !$0 { replacing = nil } }),
                            presenting: replacing) { p in
            Button("Replace") { Task { await get(p, force: true) } }
        } message: { _ in Text("The saved copy on this Mac is replaced with the one from the server. Your live ~/.claude is not touched.") }
        .confirmationDialog("Remove '\(removing?.name ?? "")' from the server?",
                            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            presenting: removing) { p in
            Button("Remove", role: .destructive) { Task { await remove(p) } }
        } message: { _ in Text("Only the server's copy is removed. Saved profiles on this Mac stay.") }
    }

    private var caption: String {
        let base = "Encrypted with your sync key; secrets redacted, history left out."
        guard store.accountSync.isUnlocked, let list = model.profiles else { return base }
        return "\(base) \(ServerProfiles.countText(list))"
    }

    private func row(_ p: ServerProfile) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(p.name)
                Text("\(profileByteString(p.bytes)) · uploaded \(p.pushedDate.formatted(.relative(presentation: .numeric, unitsStyle: .abbreviated)))")
                    .font(.caption).foregroundStyle(.secondary).monospacedDigit()
                    .help(p.pushedDate.formatted(date: .abbreviated, time: .shortened))
            }
            Spacer()
            Button("Get") {
                if saved.contains(p.name) { replacing = p } else { Task { await get(p, force: false) } }
            }
            .buttonStyle(.glass)
            .help("Download it as a saved profile. Nothing is applied.")
            Button("Remove…") { removing = p }
                .buttonStyle(.destructive)
                .help("Remove it from the server")
        }
        .disabled(model.working)
    }

    private func get(_ p: ServerProfile, force: Bool) async {
        if let error = await model.perform(ServerProfiles.pull(p.name, force: force), store.accountSync.cli) {
            return store.flash(error, error: true)
        }
        store.flash("Got '\(p.name)' from the server. Review it, then Apply.")
        await onGot(p.name)
    }

    private func remove(_ p: ServerProfile) async {
        if let error = await model.perform(ServerProfiles.remove(p.name), store.accountSync.cli) {
            return store.flash(error, error: true)
        }
        store.flash("Removed '\(p.name)' from the server")
    }
}
