import HaryXCore
import SwiftUI

/// State of the This machine section: the agent inventory, its filters and the row in the side panel.
@MainActor @Observable
final class AgentInventoryModel {
    var inventory: AgentInventory?
    var loading = false
    var error: String?
    /// The saved profile to compare with, or nil.
    var against: String?
    /// A search typed for one kind does not carry over to another, where it would hide every row.
    var kind = "skill" { didSet { if kind != oldValue { query = "" } } }
    var onlyGaps = false
    var query = ""
    var selection: AgentInventory.Item?
    /// The share being previewed in its sheet.
    var skillSheet: SkillSheet.Mode?
    var share: AgentShareRequest?
    /// The last share applied, until it is undone or dismissed.
    var shared: AgentSharePlan?
    /// Only the newest read lands: changing the compare profile mid-read must not show the older answer.
    private var generation = 0

    func load(_ cli: CSwapCLI?) async {
        guard let cli else { return }
        generation += 1
        let mine = generation
        loading = true
        error = nil
        defer { if mine == generation { loading = false } }
        do {
            let inv = try await cli.json(AgentInventory.self, ProfileArgs.agents(against: against), decoder: ProfileJSON.decoder)
            guard mine == generation else { return }
            inventory = inv
            selection = selection.flatMap { s in inv.rows(kind: s.kind).first { $0.id == s.id } }
        } catch {
            guard mine == generation else { return }
            self.error = error.localizedDescription
        }
    }

    /// Restores the backup the last share made, then reads the table again. Throws the CLI's error.
    func undoShare(_ cli: CSwapCLI?) async throws {
        guard let cli, let backup = shared?.backupId else { return }
        try await cli.checked(ProfileArgs.rollback(backup))
        shared = nil
        await load(cli)
    }
}

/// Setup profiles' first section: every skill, MCP server and plugin on this Mac, a column per agent.
struct AgentInventorySection: View {
    @Environment(AppStore.self) private var store
    @Bindable var model: AgentInventoryModel
    let profiles: [String]
    @State private var undoing = false
    /// Set when a row is clicked, so the arrow keys move from there.
    @FocusState private var tableFocused: Bool

    private static let rowHeight: CGFloat = 28
    /// Rows shown before the table scrolls: a whole number, so the last one is never cut in half.
    private static let visibleRows = 12

    var body: some View {
        Section {
            if let inv = model.inventory, inv.agents.isEmpty, !model.loading, model.error == nil {
                Text("No coding agent found on this Mac.").foregroundStyle(.secondary)
            } else {
                if let shared = model.shared { sharedNotice(shared) }
                HStack {
                    controls
                    if model.kind == "skill" {
                        Spacer()
                        Button("Install skill…") { model.skillSheet = .install }
                    }
                }
                Toggle(isOn: $model.onlyGaps) {
                    Text("Only gaps")
                    Text("Rows where an agent lacks the item or has a different copy")
                }
                SettingRow("Compare with", caption: "A saved profile; every agent it holds") {
                    Picker("Compare with", selection: $model.against) {
                        Text("None").tag(String?.none)
                        if !profiles.isEmpty { Divider() }
                        ForEach(profiles, id: \.self) { Text($0).tag(Optional($0)) }
                    }
                }
                if showsSearch {
                    TextField("Search", text: $model.query, prompt: Text("Search \(model.kind == "mcp" ? kindTitle : kindTitle.lowercased())"))
                        .textFieldStyle(.roundedBorder)
                }
                tableArea
            }
        } header: {
            Text("This machine")
        } footer: {
            if let inv = model.inventory, !inv.agents.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    AgentCellLegend()
                    if !inv.notInstalled.isEmpty {
                        Text("Not on this Mac: " + ListFormatter.localizedString(byJoining: inv.notInstalled.map(inv.agentName)))
                    }
                }
            }
        }
    }

    /// The kind switch. The page has one Refresh, in the toolbar, and it reads this table too.
    private var controls: some View {
        Picker("Show", selection: $model.kind) {
            ForEach(AgentInventory.kinds, id: \.id) { kind in
                Text(model.inventory.map { "\(kind.title) \($0.rows(kind: kind.id).count)" } ?? kind.title).tag(kind.id)
            }
        }
        .pickerStyle(.segmented).labelsHidden().fixedSize()
    }

    /// "Shared 12 items · Undo", or which item failed. Undo restores the share's backup.
    private func sharedNotice(_ shared: AgentSharePlan) -> some View {
        HStack(spacing: 8) {
            Label(shared.resultText, systemImage: shared.failed == nil ? "checkmark.circle" : "exclamationmark.triangle")
                .foregroundStyle(shared.failed == nil ? Color.primary : Brand.warn)
                .fixedSize(horizontal: false, vertical: true)
            Spacer()
            if shared.backupId != nil {
                Button("Undo") { Task { await undo() } }
                    .buttonStyle(.glass)
                    .help("Restore every file the share changed")
                    .disabled(undoing)
            }
            Button { model.shared = nil } label: { Image(systemName: "xmark") }
                .buttonStyle(.borderless)
                .help("Dismiss")
                .accessibilityLabel("Dismiss the share notice")
        }
    }

    private func undo() async {
        undoing = true
        defer { undoing = false }
        do {
            try await model.undoShare(store.cli)
            store.flash("Restored the files the share changed")
        } catch { store.flash(error.localizedDescription, error: true) }
    }

    private var kindTitle: String { AgentInventory.kinds.first { $0.id == model.kind }?.title ?? model.kind }

    private var showsSearch: Bool { (model.inventory?.rows(kind: model.kind).count ?? 0) > 7 }

    @ViewBuilder private var tableArea: some View {
        if let error = model.error {
            VStack(alignment: .leading, spacing: 8) {
                Label(error, systemImage: "exclamationmark.triangle").foregroundStyle(Brand.limit)
                    .fixedSize(horizontal: false, vertical: true)
                Button("Retry") { Task { await model.load(store.cli) } }.buttonStyle(.glass)
            }
        } else if model.loading || model.inventory == nil {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(model.against.map { "Comparing with \($0)…" } ?? "Reading this Mac's agents…").foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, minHeight: 160)
        } else if let inv = model.inventory {
            table(inv)
        }
    }

    private func table(_ inv: AgentInventory) -> some View {
        let rows = inv.rows(kind: model.kind, onlyGaps: model.onlyGaps, query: showsSearch ? model.query : "")
        return VStack(spacing: 0) {
            AgentTableHeader(inventory: inv, kind: model.kind) { model.share = $0 }
            Divider()
            if rows.isEmpty {
                emptyTable
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(rows) { item in
                                AgentTableRow(inventory: inv, item: item, selected: model.selection?.id == item.id,
                                              emphasized: tableFocused) {
                                    model.selection = item
                                    tableFocused = true
                                }
                                .frame(height: Self.rowHeight)
                                Divider()
                            }
                        }
                    }
                    // Shown while the list overflows, so the rows past the box are not a secret.
                    .scrollIndicators(.visible)
                    .frame(height: CGFloat(min(rows.count, Self.visibleRows)) * (Self.rowHeight + 1))
                    .focusable()
                    .focused($tableFocused)
                    // A selected row shows the focus, as in a native list (accent while focused,
                    // grey when not); the box keeps a ring only while focused with nothing selected.
                    .focusEffectDisabled(model.selection != nil)
                    .onMoveCommand { move($0, in: rows, proxy: proxy) }
                    .onExitCommand { model.selection = nil }
                }
            }
        }
    }

    /// Up and down step the selection (and the side panel) through the rows shown, keeping it in view.
    private func move(_ direction: MoveCommandDirection, in rows: [AgentInventory.Item], proxy: ScrollViewProxy) {
        let step = direction == .down ? 1 : direction == .up ? -1 : 0
        guard step != 0, !rows.isEmpty else { return }
        let current = model.selection.flatMap { s in rows.firstIndex { $0.id == s.id } }
        let next = current.map { min(max($0 + step, 0), rows.count - 1) } ?? 0
        model.selection = rows[next]
        proxy.scrollTo(rows[next].id)
    }

    /// Why the table is empty, in the words the Windows app uses, with a way out of a search.
    private var emptyTable: some View {
        let query = showsSearch ? model.query.trimmingCharacters(in: .whitespaces) : ""
        return VStack(spacing: 6) {
            Text(!query.isEmpty ? "Nothing matches \u{201C}\(query)\u{201D}."
                 : model.onlyGaps ? "No gaps: every agent has the same copy."
                 : "No \(kindTitle.lowercased()) found.")
                .foregroundStyle(.secondary)
            if !query.isEmpty {
                Button("Clear Search") { model.query = "" }.buttonStyle(.glass).controlSize(.small)
            }
        }
        .frame(maxWidth: .infinity, minHeight: Self.rowHeight * 3)
    }
}

/// Fixed widths shared by the header and the rows, so the columns line up.
enum AgentColumn {
    /// Wide enough for "Antigravity" and the menu chevron on one line.
    static let agent: CGFloat = 68
    static let profile: CGFloat = 110
    /// The name keeps at least this much, so adding the compare column cannot squeeze it to a stub.
    static let name: CGFloat = 130
}

/// Column headings; each agent's is a menu that previews copying what that agent lacks.
struct AgentTableHeader: View {
    let inventory: AgentInventory
    /// The kind on show: a column's share copies only that kind, as on Windows.
    let kind: String
    let share: (AgentShareRequest) -> Void

    /// Skills and MCP servers can be shared; plugins cannot.
    private var shareable: Bool { kind != "plugin" }

    var body: some View {
        HStack(spacing: 0) {
            Text("Name").frame(minWidth: AgentColumn.name, maxWidth: .infinity, alignment: .leading)
            ForEach(inventory.agents) { agent in
                Group {
                    if shareable { menu(agent) } else { heading(agent, chevron: false) }
                }
                .frame(width: AgentColumn.agent)
                .help(agent.error ?? (shareable ? "\(agent.home) · click to copy what \(agent.name) lacks" : agent.home))
                .accessibilityLabel(agent.error.map { "\(agent.name), could not read everything: \($0)" } ?? agent.name)
            }
            if let against = inventory.against {
                VStack(spacing: 0) {
                    Text(against.profile).lineLimit(1).truncationMode(.middle)
                    Text(coversText(against)).font(.caption2).foregroundStyle(.tertiary).lineLimit(1)
                }
                .frame(width: AgentColumn.profile)
                .help("Saved profile \(against.profile), compared for \(ListFormatter.localizedString(byJoining: against.covers.map(inventory.agentName)))")
            }
        }
        .font(.caption).foregroundStyle(.secondary)
        .padding(.horizontal, 6).padding(.vertical, 4)
        .accessibilityAddTraits(.isHeader)
    }

    private func menu(_ agent: AgentInventory.Agent) -> some View {
        let noun = AgentInventory.kinds.first { $0.id == kind }?.title ?? kind
        let what = kind == "mcp" ? noun : noun.lowercased()
        return Menu {
            Button("Copy the \(what) \(agent.name) lacks…") { share(AgentShareRequest(to: agent.id, kind: kind)) }
            Button("Copy the \(what) \(agent.name) lacks, including different copies…") {
                share(AgentShareRequest(to: agent.id, kind: kind, replace: true))
            }
        } label: { heading(agent, chevron: true) }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        .accessibilityHint("Opens a menu to copy the \(what) \(agent.name) lacks")
    }

    private func heading(_ agent: AgentInventory.Agent, chevron: Bool) -> some View {
        HStack(spacing: 2) {
            if agent.error != nil {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Brand.warn)
            }
            Text(agent.name).lineLimit(2).multilineTextAlignment(.center)
            // The heading is a menu; the chevron says so, as on Windows.
            if chevron {
                Image(systemName: "chevron.down").font(.system(size: 7, weight: .semibold)).foregroundStyle(.tertiary)
            }
        }
    }

    private func coversText(_ against: AgentInventory.Against) -> String {
        against.covers.count == 1 ? "\(inventory.agentName(against.covers[0])) only" : "\(against.covers.count) agents"
    }
}

struct AgentTableRow: View {
    let inventory: AgentInventory
    let item: AgentInventory.Item
    let selected: Bool
    /// The table has keyboard focus: the selection is drawn in the accent, otherwise in grey.
    var emphasized = true
    let select: () -> Void

    var body: some View {
        Button(action: select) {
            HStack(spacing: 0) {
                Text(item.name).lineLimit(1).truncationMode(.middle)
                    .frame(minWidth: AgentColumn.name, maxWidth: .infinity, alignment: .leading)
                ForEach(inventory.agents) { agent in
                    Group {
                        // A row only in the compared profile has no agent cells.
                        if !item.agents.isEmpty {
                            AgentCellMark(cell: AgentInventory.cell(item, agent: agent.id), agent: agent.name)
                        }
                    }
                    .frame(width: AgentColumn.agent)
                }
                if let against = inventory.against {
                    let summary = inventory.compareSummary(kind: item.kind, name: item.name)
                    Text(summary ?? "")
                        .font(.caption).foregroundStyle(summary == "same" ? .secondary : .primary)
                        .lineLimit(1).truncationMode(.tail)
                        .frame(width: AgentColumn.profile)
                        .help(summary ?? "")
                        .accessibilityLabel("\(against.profile): \(summary ?? "not compared")")
                }
            }
            .padding(.horizontal, 6)
            .frame(maxHeight: .infinity)
            .background(selected ? (emphasized ? Color.accentColor.opacity(0.18) : Color.primary.opacity(0.08)) : .clear)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// One cell: an SF Symbol for the state, its words for VoiceOver and the hover help.
struct AgentCellMark: View {
    let cell: AgentInventory.Cell
    let agent: String

    var body: some View {
        mark
            .help(cell.words.prefix(1).uppercased() + cell.words.dropFirst())
            .accessibilityLabel("\(agent): \(cell.words)")
    }

    @ViewBuilder private var mark: some View {
        switch cell {
        case .uses: Image(systemName: "checkmark").foregroundStyle(.primary)
        case .missing: Image(systemName: "circle.fill").font(.system(size: 4)).foregroundStyle(.tertiary)
        case .differs: Image(systemName: "notequal").foregroundStyle(Brand.warn)
        case .off: Image(systemName: "slash.circle").foregroundStyle(.secondary)
        case .problem(let status):
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(status == "broken" ? Brand.limit : Brand.warn)
        }
    }
}

/// The key to the cell symbols, one caption line under the table, drawn as the cells draw them.
struct AgentCellLegend: View {
    var body: some View {
        Text("""
        \(Text(Image(systemName: "checkmark"))) uses it   \
        \(Text(Image(systemName: "notequal")).foregroundStyle(Brand.warn)) different copy   \
        \(Text(Image(systemName: "circle.fill")).font(.system(size: 4)).baselineOffset(3).foregroundStyle(.tertiary)) does not have it   \
        \(Text(Image(systemName: "slash.circle"))) off   \
        \(Text(Image(systemName: "exclamationmark.triangle.fill")).foregroundStyle(Brand.warn)) needs attention
        """)
        .accessibilityLabel("Key: checkmark, uses it; not equal, different copy; dot, does not have it; slashed circle, off; warning, needs attention")
    }
}
