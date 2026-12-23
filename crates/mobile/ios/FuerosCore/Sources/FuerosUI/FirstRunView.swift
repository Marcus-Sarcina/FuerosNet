// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore

public struct FirstRunView: View {
    @Bindable var model: ShellModel
    let isAddingAnother: Bool

    @State private var mode: SetupMode = .choose
    @State private var generatedEntropy: Data?
    @State private var generatedWords: [String] = []
    @State private var typedPhrase = ""
    @State private var alias = ""
    @State private var errorText: String?

    enum SetupMode {
        case choose
        case create
        case restore
    }

    public init(model: ShellModel, isAddingAnother: Bool = false) {
        self.model = model
        self.isAddingAnother = isAddingAnother
    }

    public var body: some View {
        let theme = model.theme
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                Text(isAddingAnother ? "New Identity" : "Fueros")
                    .font(.largeTitle.bold())
                    .foregroundStyle(theme.ink)

                Text("Your identity lives on this device alone. The 24-word phrase is the only way back if this device is lost.")
                    .font(.subheadline)
                    .foregroundStyle(theme.muted)

                switch mode {
                case .choose:
                    chooseView(theme: theme)
                case .create:
                    createView(theme: theme)
                case .restore:
                    restoreView(theme: theme)
                }

                if let errorText {
                    Text(errorText)
                        .font(.footnote)
                        .foregroundStyle(theme.warn)
                }
            }
            .padding(24)
        }
        .background(theme.ground.ignoresSafeArea())
    }

    @ViewBuilder
    private func chooseView(theme: FuerosTheme) -> some View {
        VStack(spacing: 12) {
            Button {
                do {
                    let pair = try model.generatePhrase()
                    generatedEntropy = pair.entropy
                    generatedWords = pair.words
                    errorText = nil
                    mode = .create
                } catch {
                    errorText = error.localizedDescription
                }
            } label: {
                Text("Start a new identity")
                    .frame(maxWidth: .infinity)
                    .padding()
                    .background(theme.accent)
                    .foregroundStyle(theme.onAccent)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }

            Button {
                errorText = nil
                mode = .restore
            } label: {
                Text("Restore from a 24-word phrase")
                    .frame(maxWidth: .infinity)
                    .padding()
                    .background(theme.control)
                    .foregroundStyle(theme.ink)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }
        }
    }

    @ViewBuilder
    private func createView(theme: FuerosTheme) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Write down these 24 words in order:")
                .font(.headline)
                .foregroundStyle(theme.ink)

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                ForEach(Array(generatedWords.enumerated()), id: \.offset) { idx, word in
                    HStack {
                        Text("\(idx + 1).")
                            .foregroundStyle(theme.sub)
                            .frame(width: 28, alignment: .trailing)
                        Text(word)
                            .font(.system(.body, design: .monospaced))
                            .foregroundStyle(theme.ink)
                        Spacer()
                    }
                    .padding(.vertical, 4)
                    .padding(.horizontal, 8)
                    .background(theme.sunken)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                }
            }

            TextField("Display name", text: $alias)
                .textFieldStyle(.roundedBorder)

            HStack {
                Button("Back") { mode = .choose }
                    .foregroundStyle(theme.muted)
                Spacer()
                Button("Continue") {
                    guard let entropy = generatedEntropy else { return }
                    do {
                        try model.createIdentity(masterEntropy: entropy, alias: alias)
                    } catch {
                        errorText = error.localizedDescription
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .background(theme.accent)
                .foregroundStyle(theme.onAccent)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }
        }
    }

    @ViewBuilder
    private func restoreView(theme: FuerosTheme) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Enter your 24 recovery words separated by spaces:")
                .font(.headline)
                .foregroundStyle(theme.ink)

            TextEditor(text: $typedPhrase)
                .font(.system(.body, design: .monospaced))
                .frame(minHeight: 110)
                .padding(8)
                .background(theme.sunken)
                .clipShape(RoundedRectangle(cornerRadius: 8))

            TextField("Display name", text: $alias)
                .textFieldStyle(.roundedBorder)

            HStack {
                Button("Back") { mode = .choose }
                    .foregroundStyle(theme.muted)
                Spacer()
                Button("Restore") {
                    do {
                        try model.restoreIdentity(typedPhrase: typedPhrase, alias: alias)
                    } catch {
                        errorText = error.localizedDescription
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .background(theme.accent)
                .foregroundStyle(theme.onAccent)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }
        }
    }
}
#endif
