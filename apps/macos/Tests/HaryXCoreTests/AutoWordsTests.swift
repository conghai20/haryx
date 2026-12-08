import Foundation
import Testing
@testable import HaryXCore

private func line(_ obj: String) -> AutoEvent? { AutoEvent.parse(line: obj) }

@Test func aNoSwitchReadsInPlainWords() {
    #expect(AutoWords.belowLine("7d 38% < 50%") == "week 38%, switches at 50%")
    #expect(AutoWords.belowLine("75% < 90%") == "usage 75%, switches at 90%")
    let e = line(#"{"event":"no-switch","ts":"2026-12-08T21:00:00Z","reason":"below-threshold","detail":"7d 38% < 50%"}"#)
    #expect(e?.summary == "Stayed: week 38%, switches at 50%")
    #expect(e?.isRoutine == true)
    let other = line(#"{"event":"no-switch","reason":"no-candidates","detail":""}"#)
    #expect(other?.summary == "No switch: no-candidates")
    #expect(other?.isRoutine == false)
}

@Test func routineChecksFoldIntoOneLine() {
    let base = Date(timeIntervalSince1970: 1_800_000_000)
    let checks = (0..<3).flatMap { i in [
        AutoEvent(kind: "poll", date: base.addingTimeInterval(Double(i) * 60), summary: "poll", severity: .info),
        AutoEvent(kind: "no-switch", date: base.addingTimeInterval(Double(i) * 60 + 1), summary: "Stayed", severity: .info,
                  isRoutine: true, reading: "week 38%, switches at 50%"),
    ] }
    let sw = AutoEvent(kind: "switch", date: base.addingTimeInterval(500), summary: "Switched", severity: .notable)
    let lines = AutoLogLine.fold(checks + [sw])
    #expect(lines.count == 2)
    #expect(lines[0].count == 3)
    #expect(lines[0].summary { _ in "21:00" } == "Checked 3 times since 21:00, no switch needed (week 38%, switches at 50%)")
    #expect(lines[1].event.kind == "switch")
}
