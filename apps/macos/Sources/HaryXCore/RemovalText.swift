/// "Remove …?" for every tool: the words, and the flag for `haryx … remove`.
public enum RemovalText {
    public static let claude = "Deletes its stored credentials and config backup. The Claude account itself is untouched."
    public static let hereButton = "Remove from This Mac"
    public static let everywhereButton = "Remove from All Machines"
    /// The same words as the Windows app (`EVERYWHERE_NOTE`).
    public static let everywhere = "All machines: your other machines remove it when they next sync."

    public static func message(_ detail: String, offersEverywhere: Bool) -> String {
        offersEverywhere ? "\(detail)\n\n\(everywhere)" : detail
    }

    public static func flags(everywhere: Bool) -> [String] { everywhere ? ["--everywhere"] : [] }
}
