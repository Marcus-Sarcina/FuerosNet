// swift-tools-version: 6.0
// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

import PackageDescription

let package = Package(
    name: "FuerosCore",
    platforms: [
        .iOS(.v17),
        .macOS(.v14),
    ],
    products: [
        .library(name: "FuerosCore", targets: ["FuerosCore"]),
        .library(name: "FuerosUI", targets: ["FuerosUI"]),
    ],
    targets: [
        .target(
            name: "FuerosFFI",
            path: "Sources/FuerosFFI",
            publicHeadersPath: "include"
        ),
        .target(
            name: "FuerosBindings",
            dependencies: ["FuerosFFI"],
            path: "Sources/FuerosBindings",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-L", "Libs", "-lrhtn_ffi"], .when(platforms: [.macOS])),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
        .target(
            name: "FuerosCore",
            dependencies: ["FuerosBindings"],
            path: "Sources/FuerosCore",
            resources: [.copy("Resources/bip39")]
        ),
        .target(
            name: "FuerosUI",
            dependencies: ["FuerosCore", "FuerosBindings"],
            path: "Sources/FuerosUI"
        ),
        .executableTarget(
            name: "FuerosCoreCheck",
            dependencies: ["FuerosCore", "FuerosBindings"],
            path: "Sources/FuerosCoreCheck"
        ),
        .testTarget(
            name: "FuerosCoreTests",
            dependencies: ["FuerosCore", "FuerosBindings"],
            path: "Tests/FuerosCoreTests"
        ),
    ]
)
