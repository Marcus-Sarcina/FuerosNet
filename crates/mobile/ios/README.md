# iOS shell

Swift over `rhtn-ffi` (Apache-2.0).

It owes what the Android shell owes: the same obligations from
`light-client-requirements.md` §1.3, §5 and §6, and the same backup
statement from design §13.7.1. The catalogue carries them as PRD-01 to
PRD-05 and PRD-07 to PRD-09, once for the application rather than once per
platform.

**Where the platforms differ, the difference is the platform's and not the
protocol's.** iOS exposes UWB through its own framework and restricts NFC
more tightly than Android does; a channel the framework will not give an
application is unavailable, which is a value the ceremony already has a
name for.

## Layout

- `FuerosCore/` — Swift Package (`macOS 14+` and `iOS 17+`) with two libraries:
  - `FuerosCore` — platform-independent Swift shell logic (`Hex`, `Identity`,
    `Custody`, `AppleShell`, `Rotation`, `Identities`, `Attach`, `Bootstrap`,
    `ResourceFrame`, `Chrome`, `Upkeep`, `Tokens`, `Palette`, `Threads`,
    `Front`, `ModelStore`, `SessionLoop`, `Bearer`, `BleBearer`, `Optical`,
    `Carriage`, `CameraBridge`, `MeetFlow`, `FuerosGateway`) over the
    UniFFI-generated `rhtn_ffi`, `rhtn_model`, and `rhtn_shell` bindings.
  - `FuerosUI` — SwiftUI shell views (`Theme`, `ShellModel`, `FirstRunView`,
    `ShellView`, `ThreadView`, `SubnetView`, `AttachView`, `MeetView`,
    `OptionsView`, `OperatorView`, `BackupView`, `RotationView`,
    `ResourceWebView`, `ResourceCarrier`) compiled and type-checked on macOS
    14+ and iOS 17+.
- `App/` — SwiftUI iOS application target (`Info.plist`, `Sources/FuerosApp.swift`).
- `project.yml` — XcodeGen specification generating `Fueros.xcodeproj`.
- `tools/build-native.sh` — builds `librhtn_ffi.a` and generates the Swift
  bindings via `uniffi-bindgen --language swift`.

## Building and testing on macOS

### Host Swift tests & FFI round-trip (Command Line Tools only)

```sh
cd crates/mobile/ios
./tools/build-native.sh --host
cd FuerosCore && swift run FuerosCoreCheck
```

With full `Xcode.app` installed, `cd FuerosCore && swift test` also runs the
Swift Testing suite in `Tests/FuerosCoreTests/`.

### iOS XCFramework & Xcode project (requires full `Xcode.app` + `xcodegen`)

```sh
cd crates/mobile/ios
./tools/build-native.sh [--releasable|--fieldtest]
xcodegen generate
```
