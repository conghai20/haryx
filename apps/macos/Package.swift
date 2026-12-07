// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "HaryX",
    platforms: [.macOS("26.0")],
    targets: [
        .target(name: "HaryXCore", path: "Sources/HaryXCore"),
        .executableTarget(name: "HaryX", dependencies: ["HaryXCore"], path: "Sources/HaryX"),
        // The desktop widget, packaged by scripts/build.sh as HaryX.app/Contents/PlugIns/HaryXWidget.appex.
        .executableTarget(
            name: "HaryXWidget", dependencies: ["HaryXCore"], path: "Sources/HaryXWidget",
            swiftSettings: [.unsafeFlags(["-application-extension"])],
            linkerSettings: [.unsafeFlags(["-Xlinker", "-application_extension"])]
        ),
        .testTarget(name: "HaryXCoreTests", dependencies: ["HaryXCore"], path: "Tests/HaryXCoreTests"),
    ]
)
