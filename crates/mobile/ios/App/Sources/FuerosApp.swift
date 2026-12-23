// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore
import FuerosUI

@main
struct FuerosApp: App {
    @State private var model: ShellModel

    init() {
        let appSupport = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first ?? FileManager.default.temporaryDirectory
        let root = appSupport.appendingPathComponent("Fueros", isDirectory: true)
        let gateway = FuerosGateway(rootURL: root)
        _model = State(initialValue: ShellModel(gateway: gateway))
    }

    var body: some Scene {
        WindowGroup {
            FuerosRootView(model: model)
        }
    }
}
#endif
