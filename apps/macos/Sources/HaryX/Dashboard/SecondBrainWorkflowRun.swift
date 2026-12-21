import HaryXCore
import SwiftUI

/// An applied workflow's Run now control: the schedule's provider, else a menu of the ready ones.
struct BrainWorkflowRunButton: View {
    let brain: BrainModel
    let workflow: BrainWorkflows.Workflow
    let providers: [BrainWorkflows.Provider]

    private var ready: [BrainWorkflows.Provider] { providers.filter(\.ready) }
    private var disabled: Bool { brain.workflowRun != nil }
    private var help: String {
        if brain.workflowRun != nil { return "Wait for the current run to finish" }
        return ready.isEmpty && workflow.schedule == nil ? BrainWorkflowSchedule.noProvider : "Run it now, read-only; its answer is saved in inbox/"
    }

    var body: some View {
        if let s = workflow.schedule {
            Button("Run now") { run(s.provider) }.buttonStyle(.glass).disabled(disabled).help(help)
        } else if ready.count == 1, let only = ready.first {
            Button("Run now") { run(only.id) }.buttonStyle(.glass).disabled(disabled).help(help)
        } else {
            Menu("Run now") {
                ForEach(ready) { p in Button("With \(p.title)") { run(p.id) } }
            }
            .fixedSize()
            .disabled(disabled || ready.isEmpty).help(help)
        }
    }

    private func run(_ provider: String) {
        brain.runWorkflow(workflow.name, provider: provider, providerTitle: BrainWorkflowRows.title(provider, providers))
    }
}

/// The dimmed lines under an applied workflow: its schedule, its last run, and Run now's progress
/// or outcome.
struct BrainWorkflowRunStatus: View {
    let brain: BrainModel
    let workflow: BrainWorkflows.Workflow
    let providers: [BrainWorkflows.Provider]

    var body: some View {
        let title = workflow.schedule.map { BrainWorkflowRows.title($0.provider, providers) } ?? ""
        if let line = BrainWorkflowSchedule.scheduleLine(workflow, providerTitle: title) {
            Text(line).font(.caption).foregroundStyle(.secondary)
        }
        if let line = BrainWorkflowSchedule.lastRunLine(workflow) {
            Text(line).font(.caption)
                .foregroundStyle(workflow.lastRun?.note == nil ? AnyShapeStyle(Brand.limit) : AnyShapeStyle(.secondary))
                .textSelection(.enabled)
        }
        if let run = brain.workflowRun, run.name == workflow.name {
            progress(run)
        } else if let outcome = brain.workflowRunOutcome, outcome.name == workflow.name {
            Label(outcome.text, systemImage: outcome.failed ? "exclamationmark.triangle.fill" : "checkmark.circle")
                .font(.caption).foregroundStyle(outcome.failed ? AnyShapeStyle(Brand.limit) : AnyShapeStyle(.secondary))
                .textSelection(.enabled)
        }
    }

    private func progress(_ run: BrainModel.WorkflowRun) -> some View {
        HStack(spacing: 8) {
            ProgressView().controlSize(.small)
            TimelineView(.periodic(from: run.startedAt, by: 1)) { context in
                Text(BrainWorkflowSchedule.runningLine(run.provider, seconds: Int(context.date.timeIntervalSince(run.startedAt))))
                    .font(.caption).monospacedDigit().foregroundStyle(.secondary)
            }
            Button("Cancel") { brain.cancelWorkflowRun() }.controlSize(.small)
        }
    }
}

enum BrainWorkflowRows {
    /// A provider's name for the copy; its id when the list doesn't know it.
    static func title(_ id: String, _ providers: [BrainWorkflows.Provider]) -> String {
        providers.first { $0.id == id }?.title ?? id
    }
}

/// When an applied workflow runs by itself on this Mac: off, every day, every week, every few hours.
struct BrainWorkflowScheduleSheet: View {
    let brain: BrainModel
    let workflow: BrainWorkflows.Workflow
    let providers: [BrainWorkflows.Provider]
    @Environment(\.dismiss) private var dismiss
    @State private var choice: BrainWorkflowSchedule.Choice
    @State private var error: String?

    init(brain: BrainModel, workflow: BrainWorkflows.Workflow, providers: [BrainWorkflows.Provider]) {
        self.brain = brain
        self.workflow = workflow
        self.providers = providers
        let first = providers.first(where: \.ready)?.id ?? ""
        _choice = State(initialValue: BrainWorkflowSchedule.Choice(workflow.schedule, provider: first))
    }

    private var ready: [BrainWorkflows.Provider] { providers.filter(\.ready) }
    private var providerOK: Bool { ready.contains { $0.id == choice.provider } }
    private var canSave: Bool { choice.repeatEvery == .off || providerOK }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Run \(workflow.name) by itself").font(.headline)
            Form {
                Picker("Repeat", selection: $choice.repeatEvery) {
                    ForEach(BrainWorkflowSchedule.Repeat.allCases) { Text($0.title).tag($0) }
                }
                .fixedSize()
                if choice.repeatEvery != .off { when; providerPicker }
            }
            .formStyle(.columns)
            Text(BrainWorkflowSchedule.explanation).font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let error { Text(error).font(.caption).foregroundStyle(Brand.limit).textSelection(.enabled) }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Save", action: save)
                    .buttonStyle(.glassProminent).keyboardShortcut(.defaultAction)
                    .disabled(!canSave || brain.running != nil)
            }
        }
        .padding(20)
        .frame(width: 440)
    }

    @ViewBuilder private var when: some View {
        if choice.repeatEvery == .weekly {
            Picker("Day", selection: $choice.weekday) {
                ForEach(BrainWorkflowSchedule.weekdays, id: \.id) { Text($0.name).tag($0.id) }
            }
            .fixedSize()
        }
        if choice.repeatEvery == .hours {
            Stepper(value: $choice.hours, in: BrainWorkflowSchedule.hoursRange) {
                Text("Every \(choice.hours) hour\(choice.hours == 1 ? "" : "s")").monospacedDigit()
            }
        } else {
            DatePicker("At", selection: Binding(
                get: { BrainWorkflowSchedule.date(fromTime: choice.time) },
                set: { choice.time = BrainWorkflowSchedule.time(from: $0) }
            ), displayedComponents: .hourAndMinute)
            .fixedSize()
        }
    }

    @ViewBuilder private var providerPicker: some View {
        if ready.isEmpty {
            LabeledContent("Provider") {
                Text(BrainWorkflowSchedule.noProvider).font(.caption).foregroundStyle(Brand.limit)
            }
        } else {
            Picker("Provider", selection: $choice.provider) {
                // A schedule's provider that is no longer ready stays visible, so the choice reads.
                if !providerOK { Text(BrainWorkflowRows.title(choice.provider, providers)).tag(choice.provider) }
                ForEach(ready) { Text($0.title).tag($0.id) }
            }
            .fixedSize()
        }
    }

    private func save() {
        error = nil
        let choice = choice
        Task {
            if await brain.scheduleWorkflow(workflow.name, choice) { dismiss() } else { error = brain.workflowActionError }
        }
    }
}
