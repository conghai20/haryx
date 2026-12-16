import AppKit
import HaryXCore
import SwiftUI

/// The Second brain page's Connections group: Notion, kept in step with the whole vault by one
/// machine. Same layout, order and words as the Windows page (`BrainConnections.svelte`).
struct SecondBrainConnections: View {
    let brain: BrainModel
    let status: BrainStatus
    @State private var connecting: BrainConnection.Service?
    @State private var confirmingDisconnect: BrainConnection.Service?
    @State private var showingPullOnly: Set<BrainConnection.Service> = []

    var body: some View {
        // One row per service; each row carries its own sheet and confirmation.
        ForEach(BrainConnection.Service.allCases, id: \.self) { service in
            if let c = BrainConnection.connection(status, service) { row(service, c) }
        }
    }

    @ViewBuilder private func row(_ service: BrainConnection.Service, _ c: BrainStatus.Connection) -> some View {
        LabeledContent {
            HStack(spacing: 8) {
                if c.connected {
                    if !c.runsHere {
                        Button("Run on this Mac") { Task { await brain.runHere(service) } }
                            .buttonStyle(.glass)
                            .disabled(brain.running != nil)
                    } else if !c.hasToken {
                        Button("Add \(service.tokenName.lowercased())…") { connecting = service }.buttonStyle(.glass)
                    }
                    Button("Disconnect…") { confirmingDisconnect = service }
                        .buttonStyle(.destructive)
                        .disabled(brain.running != nil)
                } else {
                    Button("Connect \(service.label)…") { connecting = service }
                        .buttonStyle(.glass)
                        .disabled(brain.running != nil)
                }
            }
        } label: {
            Text(c.root.map { "\(service.label) · \($0)" } ?? service.label)
            Text(BrainConnection.line(c, service: service))
                .foregroundStyle(c.state == "error" ? AnyShapeStyle(Brand.limit) : AnyShapeStyle(.secondary))
        }
        .sheet(item: $connecting) { service in BrainConnectSheet(brain: brain, service: service) }
        .confirmationDialog(
            "Disconnect \(confirmingDisconnect?.label ?? "")?",
            isPresented: Binding(get: { confirmingDisconnect != nil }, set: { if !$0 { confirmingDisconnect = nil } }),
            presenting: confirmingDisconnect
        ) { service in
            Button("Disconnect", role: .destructive) { Task { await brain.disconnect(service) } }
            Button("Cancel", role: .cancel) {}
        } message: { service in Text(service.disconnectMessage) }
        if BrainConnection.runnerStale(c) {
            Text("\(c.machine ?? "The other machine") hasn't synced \(service.label) for a day. Run it on this Mac to keep \(service.area) in step.")
                .font(.caption).foregroundStyle(Brand.limit)
        }
        if let line = BrainConnection.pullOnlyLine(c) {
            Fold(line, isExpanded: Binding(
                get: { showingPullOnly.contains(service) },
                set: { if $0 { showingPullOnly.insert(service) } else { showingPullOnly.remove(service) } }
            )) {
                ForEach(c.pullOnly, id: \.self) { Text($0).font(.caption.monospaced()).textSelection(.enabled) }
            }
            .font(.caption)
        }
    }
}

/// Paste the token (and Notion's root page link). The token reaches the CLI on stdin only.
private struct BrainConnectSheet: View {
    let brain: BrainModel
    let service: BrainConnection.Service
    @Environment(\.dismiss) private var dismiss
    @State private var token = ""
    @State private var root = ""

    private var ready: Bool {
        !token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && (service != .notion || !root.trimmingCharacters(in: .whitespaces).isEmpty)
    }

    var body: some View {
        Form {
            Section {
                Text(service.tokenHint).font(.callout).foregroundStyle(.secondary)
                Link("Open Notion integrations", destination: service.tokenURL)
                SecureField(service.tokenName, text: $token)
                if service == .notion {
                    TextField("Root page link", text: $root, prompt: Text("https://www.notion.so/…"))
                }
                Text(service.mergeHint).font(.caption).foregroundStyle(.secondary)
            } header: { Text("Connect \(service.label)") }
            if let error = brain.actionError { Text(error).foregroundStyle(Brand.limit).textSelection(.enabled) }
        }
        .formStyle(.grouped)
        .frame(width: 480)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Connect") {
                    Task {
                        await brain.connect(service, token: token, root: service == .notion ? root : nil)
                        if brain.actionError == nil { dismiss() }
                    }
                }
                .disabled(!ready || brain.running != nil)
            }
        }
        .onAppear { brain.actionError = nil }
    }
}
