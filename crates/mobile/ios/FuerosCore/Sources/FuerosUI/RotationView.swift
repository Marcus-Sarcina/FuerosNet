// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore

/// Linked key rotation flow (`design §9.0`, PRD-03): mints a fresh identity
/// linked to the active identity via signed `Recovery` so the old key stays
/// usable on other subnets until the rotated patron adopts the new key.
public struct RotationView: View {
    @Bindable var model: ShellModel
    @State private var newEntropy: Data?
    @State private var newWords: [String] = []
    @State private var statusMessage: String?

    public init(model: ShellModel) {
        self.model = model
    }

    public var body: some View {
        let theme = model.theme
        VStack(spacing: 0) {
            HStack {
                Button {
                    model.presentingRotation = false
                } label: {
                    Image(systemName: "chevron.left")
                        .foregroundStyle(theme.ink)
                }
                Text("Rotate Key")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Spacer()
            }
            .padding()
            .background(theme.chrome)

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text("Key rotation creates a new identity on this device linked to your current key. After your patron adopts the new key in a meeting, your old key departs that subnet while remaining usable elsewhere.")
                        .font(.subheadline)
                        .foregroundStyle(theme.muted)

                    if newWords.isEmpty {
                        Button("Generate Replacement Phrase") {
                            do {
                                let pair = try model.generatePhrase()
                                newEntropy = pair.entropy
                                newWords = pair.words
                                statusMessage = nil
                            } catch {
                                statusMessage = error.localizedDescription
                            }
                        }
                        .frame(maxWidth: .infinity)
                        .padding()
                        .background(theme.accent)
                        .foregroundStyle(theme.onAccent)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                    } else {
                        Text("Write down the replacement 24-word phrase:")
                            .font(.headline)
                            .foregroundStyle(theme.ink)

                        LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 6) {
                            ForEach(Array(newWords.enumerated()), id: \.offset) { idx, word in
                                HStack {
                                    Text("\(idx + 1).")
                                        .foregroundStyle(theme.sub)
                                        .frame(width: 26, alignment: .trailing)
                                    Text(word)
                                        .font(.system(.caption, design: .monospaced))
                                        .foregroundStyle(theme.ink)
                                    Spacer()
                                }
                                .padding(6)
                                .background(theme.sunken)
                                .clipShape(RoundedRectangle(cornerRadius: 6))
                            }
                        }

                        Button("Begin Linked Rotation") {
                            beginNow()
                        }
                        .frame(maxWidth: .infinity)
                        .padding()
                        .background(theme.accent)
                        .foregroundStyle(theme.onAccent)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                    }

                    if let statusMessage {
                        Text(statusMessage)
                            .font(.footnote)
                            .foregroundStyle(theme.warn)
                    }
                }
                .padding(20)
            }
            .background(theme.ground)
        }
    }

    private func beginNow() {
        guard let priorId = model.activeId,
              let entropy = newEntropy else {
            statusMessage = "Missing active identity or generated phrase."
            return
        }
        guard var priorSeeds = model.gateway.store.heldSeedsForRotation(for: priorId) else {
            statusMessage = "Could not unseal prior identity seeds."
            return
        }
        defer { priorSeeds.resetBytes(in: 0..<priorSeeds.count) }
        do {
            var freshSeeds = try Identity.seeds(master: entropy)
            defer { freshSeeds.resetBytes(in: 0..<freshSeeds.count) }
            let newId = try model.gateway.store.beginRotation(newSeeds: freshSeeds, priorSeeds: priorSeeds)
            model.gateway.wireThreads()
            model.gateway.session.start(for: newId)
            model.refreshFromGateway()
            model.presentingRotation = false
        } catch {
            statusMessage = "Rotation refused: \(error.localizedDescription)"
        }
    }
}
#endif
