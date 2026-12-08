import Testing
@testable import HaryXCore

@Suite struct ThresholdRuleTests {
    @Test func claudeAndCodexStateTheirRanges() {
        #expect(ThresholdRule.claude.rangeText == "50–99.9%")
        #expect(ThresholdRule.codex.rangeText == "50–100%")
    }

    @Test func clampsIntoRange() {
        #expect(ThresholdRule.claude.clamped(100) == 99.9)
        #expect(ThresholdRule.claude.clamped(10) == 50)
        #expect(ThresholdRule.codex.clamped(95) == 95)
    }

    @Test func lineSitsAlongTheStaff() {
        #expect(ThresholdRule.fraction(90) == 0.9)
        #expect(ThresholdRule.fraction(140) == 1)
        #expect(ThresholdRule.fraction(-3) == 0)
    }

    @Test func tierFollowsTheLine() {
        #expect(ThresholdRule.tier(pct: 40, line: 90) == .onPace)
        #expect(ThresholdRule.tier(pct: 70, line: 60) == .near)
        #expect(ThresholdRule.tier(pct: 86, line: 95) == .near)
        #expect(ThresholdRule.tier(pct: 100, line: 95) == .limit)
    }

    @Test func captionSaysWhereItSwitches() {
        #expect(ThresholdRule.caption(pct: 42.4, account: "Work", line: 90, verb: "switches") == "Now 42% on Work · switches at 90%")
        #expect(ThresholdRule.caption(pct: nil, account: nil, line: 99.9, verb: "switches") == "No reading yet · switches at 99.9%")
        #expect(ThresholdRule.caption(pct: 63, account: nil, line: 90, verb: "skips") == "Now 63% · skips at 90%")
    }
}
