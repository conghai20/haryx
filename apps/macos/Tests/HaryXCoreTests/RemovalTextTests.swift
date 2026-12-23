import Testing
@testable import HaryXCore

@Test func removalTextMentionsOtherMachinesOnlyWhenOffered() {
    #expect(RemovalText.message("Forgets it.", offersEverywhere: false) == "Forgets it.")
    #expect(RemovalText.message("Forgets it.", offersEverywhere: true)
        == "Forgets it.\n\nAll machines: your other machines remove it when they next sync.")
    #expect(RemovalText.flags(everywhere: false).isEmpty)
    #expect(RemovalText.flags(everywhere: true) == ["--everywhere"])
}
