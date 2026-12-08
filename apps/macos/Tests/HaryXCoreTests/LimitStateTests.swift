import Foundation
import Testing
@testable import HaryXCore

private let now = Date(timeIntervalSince1970: 1_800_000_000)

@Test func aReadingNamesItsTierInWords() {
    #expect(LimitCopy.cue(pct: nil, aheadOfPace: true) == nil)
    #expect(LimitCopy.cue(pct: 40, aheadOfPace: false) == nil)
    #expect(LimitCopy.cue(pct: 40, aheadOfPace: true) == "ahead of pace")
    #expect(LimitCopy.cue(pct: 85, aheadOfPace: false) == "near limit")
    #expect(LimitCopy.cue(pct: 101, aheadOfPace: true) == "at limit")
}

@Test func atLimitGivesTheResetOnlyWhileItIsAhead() {
    #expect(LimitCopy.atLimitUntil(nil, now: now) == "At limit")
    #expect(LimitCopy.atLimitUntil(now.addingTimeInterval(-60), now: now) == "At limit")
    #expect(LimitCopy.atLimitUntil(now.addingTimeInterval(3600), now: now).hasPrefix("At limit until "))
}

@Test func aFeedAccountIsAtLimitWhenAnyWindowIsUsedUp() {
    let reset = now.addingTimeInterval(3600)
    let windows = [Feed.Window(kind: "fiveHour", label: "5-hour", pct: 40),
                   Feed.Window(kind: "sevenDay", label: "Week", pct: 100, resetsAt: reset)]
    #expect(Feed.atLimit(windows))
    #expect(Feed.limitResetsAt(windows) == reset)
    #expect(!Feed.atLimit([Feed.Window(kind: "fiveHour", label: "5-hour", pct: 99)]))
}

@Test func aPastRunOutIsAFactAndAnOldReadingIsStale() {
    #expect(LimitCopy.runOut(now.addingTimeInterval(-60), clock: "21:01", now: now) == ("5-hour", "Ran out at 21:01", true))
    #expect(LimitCopy.runOut(now.addingTimeInterval(60), clock: "21:01", now: now) == ("5-hour run-out", "21:01", false))
    #expect(!LimitCopy.isStale(ageSeconds: 170, refreshSeconds: 60))
    #expect(LimitCopy.isStale(ageSeconds: 181, refreshSeconds: 60))
}
