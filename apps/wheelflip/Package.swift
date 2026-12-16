// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "WheelFlip",
    platforms: [.macOS(.v13)],
    targets: [
        .target(name: "WheelFlipCore"),
        .executableTarget(name: "WheelFlip", dependencies: ["WheelFlipCore"]),
        .testTarget(name: "WheelFlipCoreTests", dependencies: ["WheelFlipCore"]),
    ]
)
