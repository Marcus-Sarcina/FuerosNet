// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import CryptoKit
import SwiftUI
import FuerosCore

/// Encrypted archive & store backup screen (`design §13.7.1`, PRD-02).
public struct BackupView: View {
    @Bindable var model: ShellModel
    @State private var statusMessage: String?
    @State private var lastExportURL: URL?

    public init(model: ShellModel) {
        self.model = model
    }

    public var body: some View {
        let theme = model.theme
        VStack(spacing: 0) {
            HStack {
                Button {
                    model.presentingBackup = false
                } label: {
                    Image(systemName: "chevron.left")
                        .foregroundStyle(theme.ink)
                }
                Text("Backup")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Spacer()
            }
            .padding()
            .background(theme.chrome)

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text("A backup carries your archive and sealed captures encrypted under a key derived from your identity. It never carries your seed phrase — keep both to restore on a new device.")
                        .font(.subheadline)
                        .foregroundStyle(theme.muted)

                    Button("Export Encrypted Backup") {
                        exportNow()
                    }
                    .frame(maxWidth: .infinity)
                    .padding()
                    .background(theme.accent)
                    .foregroundStyle(theme.onAccent)
                    .clipShape(RoundedRectangle(cornerRadius: 10))

                    if let statusMessage {
                        Text(statusMessage)
                            .font(.footnote.monospaced())
                            .foregroundStyle(theme.ink)
                            .padding(12)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(theme.sunken)
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                    }
                }
                .padding(20)
            }
            .background(theme.ground)
        }
    }

    private func exportNow() {
        guard let by = model.activeId else {
            statusMessage = "No active identity."
            return
        }
        do {
            let blob = try model.gateway.store.exportBackup(by: by)
            let hash = SHA256.hash(data: blob).prefix(8).map { String(format: "%02x", $0) }.joined()
            let dir = model.gateway.store.rootURL.appendingPathComponent("exports", isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let file = dir.appendingPathComponent("fueros-backup-\(by.prefix(8))-\(hash).rhtnbak")
            try blob.write(to: file, options: .atomic)
            lastExportURL = file
            statusMessage = "Exported \(blob.count) bytes (sha256 \(hash)…)\nSaved to \(file.lastPathComponent)"
        } catch {
            statusMessage = "Export refused: \(error.localizedDescription)"
        }
    }
}
#endif
