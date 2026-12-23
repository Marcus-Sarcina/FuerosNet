// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore

public struct OptionsView: View {
    @Bindable var model: ShellModel
    @State private var confirmingWipe = false

    public init(model: ShellModel) {
        self.model = model
    }

    public var body: some View {
        let theme = model.theme
        VStack(spacing: 0) {
            HStack {
                Button {
                    model.navigateBack()
                } label: {
                    Image(systemName: "chevron.left")
                        .foregroundStyle(theme.ink)
                }
                Text("Options")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Spacer()
            }
            .padding()
            .background(theme.chrome)

            List {
                Section("Connection") {
                    Button {
                        model.presentingAttach = true
                    } label: {
                        Text(Attach.statusLine(model.statusLine))
                            .foregroundStyle(theme.ink)
                    }
                }

                Section("Appearance") {
                    Picker("Mode", selection: $model.mode) {
                        Text("Dark").tag(Palette.Mode.dark)
                        Text("Light").tag(Palette.Mode.light)
                    }
                    Picker("Palette", selection: $model.scheme) {
                        ForEach(Palette.Scheme.allCases, id: \.self) { s in
                            Text(s.label).tag(s)
                        }
                    }
                }

                Section("Identities") {
                    ForEach(model.heldIdentities, id: \.id) { held in
                        HStack {
                            Circle()
                                .fill(Color(argb: model.identityColours[held.id] ?? Tokens.Rail.orb))
                                .frame(width: 14, height: 14)
                            VStack(alignment: .leading) {
                                Text(Identities.label(held))
                                    .foregroundStyle(theme.ink)
                                Text(String(held.id.prefix(16)) + "…")
                                    .font(.caption.monospaced())
                                    .foregroundStyle(theme.sub)
                            }
                            Spacer()
                            if held.id == model.activeId {
                                Text("active")
                                    .font(.caption)
                                    .foregroundStyle(theme.accent)
                            }
                        }
                        .contentShape(Rectangle())
                        .onTapGesture {
                            model.chooseActive(held.id)
                        }
                    }
                    Button(Identities.anotherRowLabel) {
                        model.presentingAddIdentity = true
                    }
                }

                Section("Device") {
                    Button("Operator & Infrastructure") {
                        model.presentingOperator = true
                    }
                    Button("Backup & Restore") {
                        model.presentingBackup = true
                    }
                    Button("Rotate Key") {
                        model.presentingRotation = true
                    }
                    Button(role: .destructive) {
                        confirmingWipe = true
                    } label: {
                        Text("Wipe this device")
                    }
                }
            }
        }
        .background(theme.ground)
        .confirmationDialog(
            "Wipe this device?",
            isPresented: $confirmingWipe,
            titleVisibility: .visible
        ) {
            Button("Wipe all identities", role: .destructive) {
                model.wipeDevice()
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The 24-word recovery phrases and a backup are the only way back.")
        }
    }
}
#endif
