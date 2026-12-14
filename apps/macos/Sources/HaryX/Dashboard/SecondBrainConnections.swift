import AppKit
import HaryXCore
import SwiftUI

/// The Second brain page's Connections group: Notion and Excalidraw+, each mirrored into a vault
/// folder by one machine, and Import Excalidraw link. Same layout, order and words as the Windows
/// page (`BrainConnections.svelte`).
struct SecondBrainConnections: View {
    let brain: BrainModel
    let status: BrainStatus
    @State private var connecting: BrainConnection.Service?
    @State private var importing = false

    var body: some View {
        ForEach(BrainConnection.Service.allCases, id: \.self) { service in
            if let c = BrainConnection.connection(status, service) { row(service, c) }
        }
        SettingActions {
            Button("Import Excalidraw link…") { importing = true }
                .buttonStyle(.glass)
                .disabled(brain.running != nil)
            Text("A drawing from excalidraw.com, saved in drawings/.").font(.caption).foregroundStyle(.secondary)
        }
        .sheet(item: $connecting) { service in BrainConnectSheet(brain: brain, service: service) }
        .sheet(isPresented: $importing) { BrainImportSheet(brain: brain, vault: status.path) }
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
                    Button("Disconnect") { Task { await brain.disconnect(service) } }
                        .buttonStyle(.glass)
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
        if BrainConnection.runnerStale(c) {
            Text("\(c.machine ?? "The other machine") hasn't synced \(service.label) for a day. Run it on this Mac to keep \(service.area) in step.")
                .font(.caption).foregroundStyle(Brand.limit)
        }
        if let line = BrainConnection.pullOnlyLine(c) {
            DisclosureGroup(line) {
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
                Link("Open \(service == .notion ? "Notion integrations" : "Excalidraw+")", destination: service.tokenURL)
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

private struct BrainImportSheet: View {
    let brain: BrainModel
    let vault: String?
    @Environment(\.dismiss) private var dismiss
    @State private var link = ""

    var body: some View {
        Form {
            Section {
                TextField("Share link", text: $link, prompt: Text("https://excalidraw.com/#json=…"))
                Text("In Excalidraw: Share › Shareable link. The drawing is saved in drawings/ and opens in Obsidian.")
                    .font(.caption).foregroundStyle(.secondary)
            } header: { Text("Import Excalidraw link") }
            if let error = brain.actionError { Text(error).foregroundStyle(Brand.limit).textSelection(.enabled) }
        }
        .formStyle(.grouped)
        .frame(width: 480)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Import") {
                    Task {
                        guard let path = await brain.importDrawing(link) else { return }
                        if let vault { NSWorkspace.shared.selectFile((vault as NSString).appendingPathComponent(path), inFileViewerRootedAtPath: "") }
                        dismiss()
                    }
                }
                .disabled(!BrainConnection.isShareLink(link) || brain.running != nil)
            }
        }
        .onAppear { brain.actionError = nil }
    }
}
