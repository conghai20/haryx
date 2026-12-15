import AppKit
import HaryXCore
import SwiftUI
import UniformTypeIdentifiers

/// State of the Setup Profiles section: saved profiles and the inventory of the one selected.
@MainActor @Observable
final class ProfilesModel {
    var profiles: [ProfileSummary] = []
    var selected = ProfileJSON.defaultName
    var inventory: ProfileInventory?
    var loading = false
    var error: String?

    var selectedSummary: ProfileSummary? { profiles.first { $0.name == selected } }

    func reload(_ cli: CSwapCLI?) async {
        guard let cli else { return }
        loading = true
        defer { loading = false }
        do {
            profiles = try await cli.json(ProfileList.self, ProfileArgs.list(), decoder: ProfileJSON.decoder).profiles
            if selected != ProfileJSON.defaultName, !profiles.contains(where: { $0.name == selected }) {
                selected = ProfileJSON.defaultName
            }
            inventory = try await cli.json(ProfileInventory.self, ProfileArgs.show(selected), decoder: ProfileJSON.decoder)
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }
}

struct ProfilesPane: View {
    @Environment(AppStore.self) private var store
    @State private var showingProfiles = false
    @State private var model = ProfilesModel()
    @State private var sheet: ProfileSheet?
    @State private var confirmDelete = false
    @State private var confirmRollback = false
    @State private var toggled: Set<String> = []
    @State private var agents = AgentInventoryModel()
    @State private var server = ServerProfilesModel()

    var body: some View {
        Group {
            if store.cli?.flavor == .cswap {
                ContentUnavailableView("Profiles need haryx", systemImage: "shippingbox",
                                       description: Text("Setup profiles are a haryx feature; cswap does not have them."))
            } else {
                content
            }
        }
        .task { await model.reload(store.cli) }
        .task { await agents.load(store.cli) }
        .onChange(of: model.selected) {
            toggled.removeAll()
            Task { await model.reload(store.cli) }
        }
        .onChange(of: agents.against) { Task { await agents.load(store.cli) } }
        // The side panel follows the table: a row of another kind is no longer on screen.
        .onChange(of: agents.kind) { if agents.selection?.kind != agents.kind { agents.selection = nil } }
        .onChange(of: model.profiles) {
            // A compared profile that was deleted leaves the menu on None.
            if let name = agents.against, !model.profiles.contains(where: { $0.name == name }) { agents.against = nil }
        }
        .sheet(item: $sheet) { kind in
            ProfileSheetView(kind: kind, model: model) { sheet = nil }
        }
        .confirmationDialog("Delete profile '\(model.selected)'?", isPresented: $confirmDelete) {
            Button("Delete", role: .destructive) { Task { await delete() } }
        } message: { Text("The saved copy is removed. Your live ~/.claude is not touched.") }
        .confirmationDialog("Undo the last apply?", isPresented: $confirmRollback) {
            Button("Restore Backup") { Task { await rollback() } }
        } message: { Text("Files and settings changed by the last apply are restored. Installed plugins and imported accounts stay.") }
    }

    private var content: some View {
        Form {
            Section {
                Picker("Setup view", selection: $showingProfiles) {
                    Text("This machine").tag(false)
                    Text("Saved profiles (\(model.profiles.count))").tag(true)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
            }
            if showingProfiles {
                if showsIntro { intro }
                header
                inventorySections
                ServerProfilesSection(model: server, saved: model.profiles.map(\.name)) { name in
                    await model.reload(store.cli)
                    if model.profiles.contains(where: { $0.name == name }) { model.selected = name }
                }
            } else {
                AgentInventorySection(model: agents, profiles: model.profiles.map(\.name))
            }
        }
        .paneFrame()
        .onChange(of: showingProfiles) { if showingProfiles { agents.selection = nil } }
        .sheet(item: $agents.skillSheet) { mode in
            SkillSheet(mode: mode, model: agents)
        }
        .sheet(item: $agents.share) { request in
            AgentShareSheet(request: request, model: agents) { agents.share = nil }
        }
        .inspector(isPresented: Binding(get: { agents.selection != nil }, set: { if !$0 { agents.selection = nil } })) {
            Group {
                if let inventory = agents.inventory, let item = agents.selection {
                    AgentItemInspector(inventory: inventory, item: item, model: agents) { agents.share = $0 }
                } else {
                    ContentUnavailableView("Select a row", systemImage: "tablecells")
                }
            }
            .inspectorColumnWidth(min: 300, ideal: 340, max: 420)
        }
        .toolbar {
            ToolbarItemGroup {
                // The page's one Refresh: this Mac's agents and the saved profiles together.
                Button {
                    Task {
                        async let profiles: Void = model.reload(store.cli)
                        async let machine: Void = agents.load(store.cli)
                        async let remote: Void = reloadServer()
                        _ = await (profiles, machine, remote)
                    }
                } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").spinning(model.loading || agents.loading || server.loading)
                }
                .help("Read this Mac's agents, the saved profiles and the ones on the server again")
                .disabled(model.loading || agents.loading || server.loading)
            }
        }
    }

    private var showsIntro: Bool { model.profiles.isEmpty && !model.loading && model.error == nil }

    /// The saved-profiles part's heading, on whichever of its sections comes first.
    private var savedHeading: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("Saved profiles")
            Text("Save your Claude Code setup to restore it later or move it to another machine.")
                .font(.caption).fontWeight(.regular).foregroundStyle(.secondary)
        }
    }

    /// Shown until the first profile is saved or imported: what a profile is, and the two ways to get one.
    private var intro: some View {
        Section {
            Text("Save a snapshot of your settings, hooks, MCP servers and plugins, or import a profile from another machine.")
                .fixedSize(horizontal: false, vertical: true)
        } header: { savedHeading }
    }

    private var header: some View {
        Section {
            HStack {
                Button("Save Snapshot…") { sheet = .save }.buttonStyle(.glassProminent)
                Button("Import…") { importFile() }.buttonStyle(.glass)
                Button("Export…") { sheet = .export }.buttonStyle(.glass)
            }
            Picker("Viewing", selection: $model.selected) {
                Text("Live setup (~/.claude)").tag(ProfileJSON.defaultName)
                if !model.profiles.isEmpty { Divider() }
                ForEach(model.profiles) { p in
                    Text(p.lastApplied ? "\(p.name) (last applied)" : p.name).tag(p.name)
                }
            }
            .disabled(model.loading)
            if let s = model.selectedSummary {
                LabeledContent("Contains", value: "\(profileByteString(s.totalBytes)) · from \(s.sourceOs) · secrets \(s.secrets)\(s.hasCredentials ? " · credentials" : "")")
            }
            if model.selected != ProfileJSON.defaultName || hasAppliedProfile {
                HStack {
                    if model.selected != ProfileJSON.defaultName {
                        Button("Apply…") { sheet = .apply(model.selected) }.buttonStyle(.glassProminent)
                        Button("Compare…") { sheet = .diff(model.selected) }
                            .buttonStyle(.glass)
                            .help("Compare this profile with the live ~/.claude")
                        // Only when it can work: signed in and unlocked (On the server says how otherwise).
                        if store.accountSync.isUnlocked {
                            Button("Upload to Sync") { Task { await upload() } }
                                .buttonStyle(.glass)
                                .disabled(uploadBlocked != nil || server.working)
                                .help(uploadBlocked ?? "Keep a copy on the HaryX server, encrypted with your sync key; secrets redacted, history left out")
                        }
                    }
                    Spacer()
                    if hasAppliedProfile {
                        Button("Undo Last Apply…") { confirmRollback = true }.buttonStyle(.glass)
                    }
                    if model.selected != ProfileJSON.defaultName {
                        Button("Delete…") { confirmDelete = true }
                            .buttonStyle(.destructive)
                            .help("Delete this saved profile")
                    }
                }
            }
        } header: {
            if !showsIntro { savedHeading }
        }
    }

    /// The last apply left a backup to restore: some profile is marked last applied.
    private var hasAppliedProfile: Bool { model.profiles.contains(where: \.lastApplied) }

    @ViewBuilder private var inventorySections: some View {
        if model.loading {
            Section { ProgressView("Reading profile…") }
        } else if let error = model.error {
            Section { Label(error, systemImage: "exclamationmark.triangle").foregroundStyle(.red) }
        } else if let inventory = model.inventory {
            // One section, so the categories are hairline rows rather than sections 28pt apart.
            Section {
                if inventory.items.isEmpty {
                    Text("No items in this setup.").foregroundStyle(.secondary)
                }
                ForEach(inventory.grouped, id: \.category) { group in
                    Fold(isExpanded: expansion(group.category, startsOpen: group.items.contains(where: \.isProblem))) {
                        LabeledContent(categoryTitle(group.category), value: ProfileInventory.summary(group.items))
                    } content: {
                        ForEach(group.items) { ProfileItemRow(item: $0) }
                    }
                }
            }
        } else {
            Section { ProgressView().frame(maxWidth: .infinity) }
        }
    }

    private func categoryTitle(_ category: String) -> String {
        let optional = ProfileCategory.all.first { $0.name == category }?.defaultOn == false
        return ProfileCategory.title(of: category) + (optional ? " (opt-in)" : "")
    }

    /// Categories start closed, except one holding an item that needs attention; `toggled` holds the
    /// categories the user has flipped from that starting state.
    private func expansion(_ category: String, startsOpen: Bool) -> Binding<Bool> {
        Binding(
            get: { startsOpen != toggled.contains(category) },
            set: { open in toggled = open == startsOpen ? toggled.subtracting([category]) : toggled.union([category]) }
        )
    }

    /// Why the selected profile cannot be uploaded now (the server is full), or nil.
    private var uploadBlocked: String? {
        ServerProfiles.uploadBlocked(model.selected, server: server.profiles ?? [])
    }

    private func reloadServer() async {
        if store.accountSync.isUnlocked { await server.reload(store.accountSync.cli) }
    }

    private func upload() async {
        let name = model.selected
        if let error = await server.perform(ServerProfiles.push(name), store.accountSync.cli) {
            return store.flash(error, error: true)
        }
        store.flash("Uploaded '\(name)' to the server")
    }

    private func importFile() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "haryx-profile") ?? .data]
        panel.allowsOtherFileTypes = true
        NSApp.activate()
        guard panel.runModal() == .OK, let url = panel.url else { return }
        sheet = .importFile(url)
    }

    private func delete() async {
        guard let cli = store.cli else { return }
        do {
            try await cli.checked(ProfileArgs.delete(model.selected))
            store.flash("Deleted profile '\(model.selected)'")
            model.selected = ProfileJSON.defaultName
            await model.reload(cli)
        } catch { store.flash(error.localizedDescription, error: true) }
    }

    private func rollback() async {
        guard let cli = store.cli else { return }
        do {
            let out = try await cli.checked(ProfileArgs.rollback())
            store.flash(AppStore.lastLine(out) ?? "Restored the last backup")
            await model.reload(cli)
        } catch { store.flash(error.localizedDescription, error: true) }
    }
}

struct ProfileItemRow: View {
    let item: ProfileItem

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Image(systemName: icon).foregroundStyle(.secondary).frame(width: 18)
                Text(item.id).font(.body.monospaced()).lineLimit(1).truncationMode(.middle)
                if item.isProblem { StatusBadge(status: item.status) }
                Spacer()
                if item.files > 0 {
                    Text("\(profileByteString(item.size)) · \(item.files) file\(item.files == 1 ? "" : "s")")
                        .font(.caption).foregroundStyle(.secondary).monospacedDigit()
                }
            }
            // A hook registered for several events reads the same each time: show it once, with a count.
            ForEach(ProfileInventory.counted(item.detail.map(Self.shortDetail)), id: \.line) { entry in
                Text(entry.count > 1 ? "\(entry.line) ×\(entry.count)" : entry.line)
                    .font(.caption.monospaced()).foregroundStyle(.secondary).lineLimit(1)
                    .truncationMode(.middle)
                    .padding(.leading, 26)
                    .help(fullDetail(entry.line))
            }
        }
    }

    /// A hook line names the script it runs, with the home folder as ~; the full command is in the
    /// hover help. Other detail lines only get the ~.
    static func shortDetail(_ line: String) -> String {
        let prefix = "hook: "
        guard line.hasPrefix(prefix) else { return HookSummary.tilde(line) }
        return prefix + HookSummary.short(String(line.dropFirst(prefix.count)))
    }

    /// The first full line behind a shortened one, for the hover help.
    private func fullDetail(_ short: String) -> String {
        HookSummary.tilde(item.detail.first { Self.shortDetail($0) == short } ?? short)
    }

    private var icon: String {
        switch item.kind {
        case "folder": "folder"
        case "mcp": "server.rack"
        case "plugin": "puzzlepiece.extension"
        case "key": "key.horizontal"
        case "accounts": "person.2"
        default: "doc"
        }
    }
}

struct StatusBadge: View {
    let status: String

    var body: some View {
        Text(status)
            .font(.caption2.weight(.semibold))
            .padding(.horizontal, 6).padding(.vertical, 1)
            .background(color.opacity(0.18), in: Capsule())
            .foregroundStyle(color)
    }

    private var color: Color { status == "broken" ? .red : .orange }
}
