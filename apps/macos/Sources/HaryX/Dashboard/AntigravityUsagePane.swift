import HaryXCore
import SwiftUI

/// AI › Usage with Antigravity picked: each account's quota left, read from Google by
/// `haryx ai --provider antigravity usage`. On open and Refresh only; never polled.
struct AntigravityUsagePane: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let agy = store.antigravity
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Text("Quota left").font(.title3.bold())
                    Spacer()
                    if agy.usageLoading { ProgressView().controlSize(.small) }
                    Button { Task { await agy.load() } } label: { Image(systemName: "arrow.clockwise") }
                        .help("Read quota from Google again")
                        .disabled(agy.usageLoading)
                }
                if let error = agy.usageError ?? agy.error {
                    Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                        .textSelection(.enabled)
                }
                if let accounts = agy.accounts {
                    if accounts.isEmpty {
                        ContentUnavailableView("No Antigravity accounts yet", systemImage: "chart.bar.xaxis",
                                               description: Text("Add one in Accounts."))
                            .padding(.top, 40)
                    } else {
                        ForEach(accounts) { account in
                            GroupBox {
                                AntigravityQuotaView(num: account.num)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(4)
                            } label: {
                                HStack(spacing: 8) {
                                    Text("\(account.num). \(account.displayName)")
                                    if let email = account.email { Text(email).foregroundStyle(.secondary) }
                                }
                            }
                        }
                    }
                } else {
                    ProgressView().frame(maxWidth: .infinity).padding(.top, 40)
                }
                Text("Antigravity is billed by plan; it reports quota left, not tokens.")
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            .padding(20)
        }
        .task { await agy.load() }
    }
}
