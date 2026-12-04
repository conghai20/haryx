import Foundation
import Testing
@testable import HaryXCore

private func contract(_ name: String) throws -> Data {
    try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../packages/contracts/haryx/\(name)"))
}

@Test func decodesTheGeminiList() throws {
    let list = try Gemini.decode(Gemini.List.self, contract("gemini-list.json"))
    #expect(list.active == 1)
    #expect(list.accounts.count == 2)
    let key = list.accounts[0], vertex = list.accounts[1]
    #expect(key.active && !vertex.active)
    #expect(key.displayName == "work")
    #expect(key.kind == "API key …1234")
    #expect(vertex.displayName == "Account 2")
    #expect(vertex.kind == "Vertex my-proj (us-central1)")
}

@Test func aVertexAccountWithAKeyNamesItsEnding() throws {
    let json = #"{"num":3,"alias":null,"credential":"vertex","keyHint":"abcd","vertex":{"project":"p","location":"eu"},"active":false}"#
    let a = try Gemini.decode(Gemini.Account.self, Data(json.utf8))
    #expect(a.kind == "Vertex p (eu), key …abcd")
}

@Test func decodesTheMutationEnvelopeAndDoctor() throws {
    let outcome = #"{"ok":true,"account":{"num":1,"alias":"work","provider":"gemini","credential":"api_key","keyHint":"1234","vertex":null,"active":false,"email":null,"quota":null},"warnings":["a project .env overrides this"]}"#
    let o = try Gemini.decode(Gemini.Outcome.self, Data(outcome.utf8))
    #expect(o.account?.num == 1)
    #expect(o.warnings == ["a project .env overrides this"])

    let missing = #"{"provider":"gemini","installed":false,"path":null,"version":null,"supported":false,"minVersion":"0.25.0","install":"npm install -g @google/gemini-cli","accounts":0}"#
    let d = try Gemini.decode(Gemini.Doctor.self, Data(missing.utf8))
    #expect(d.problem == "Gemini CLI is not installed.")
    #expect(d.install == "npm install -g @google/gemini-cli")
    let old = missing.replacingOccurrences(of: #""installed":false,"path":null,"version":null"#,
                                           with: #""installed":true,"path":"/x/gemini","version":"0.20.1""#)
    #expect(try Gemini.decode(Gemini.Doctor.self, Data(old.utf8)).problem?.contains("0.20.1 is older than 0.25.0") == true)
    let ok = old.replacingOccurrences(of: #""supported":false"#, with: #""supported":true"#)
    #expect(try Gemini.decode(Gemini.Doctor.self, Data(ok.utf8)).problem == nil)
}

/// The usage-report.json shape plus "provider", with no "history" key.
@Test func decodesAGeminiUsageReport() throws {
    var obj = try #require(JSONSerialization.jsonObject(with: contract("usage-report.json")) as? [String: Any])
    obj["history"] = nil
    obj["provider"] = "gemini"
    obj["by"] = "model"
    let r = try UsageHistory.decode(UsageHistory.Report.self, JSONSerialization.data(withJSONObject: obj))
    #expect(r.provider == "gemini")
    #expect(r.history == nil)
    #expect(r.by == "model")
    #expect(r.rows.count == 2)
    #expect(r.pricesAsOf == "2026-11-03")
    #expect(try UsageHistory.decode(UsageHistory.Report.self, contract("usage-report.json")).provider == nil)
}
