// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore
import FuerosBindings

/// Screen to attach the active identity to a serving node by keyhash + IP:port
/// (`light-client-requirements.md` §4).
public struct AttachView: View {
    @Bindable var model: ShellModel
    @State private var nodeHex = ""
    @State private var address = ""
    @State private var validationError: String?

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
                Text("Serving Node")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Spacer()
            }
            .padding()
            .background(theme.chrome)

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text(Attach.statusLine(model.statusLine))
                        .font(.subheadline)
                        .foregroundStyle(theme.muted)

                    VStack(alignment: .leading, spacing: 6) {
                        Text("Node keyhash (64 hex characters)")
                            .font(.caption)
                            .foregroundStyle(theme.sub)
                        TextField("0000…", text: $nodeHex)
                            .font(.system(.body, design: .monospaced))
                            .textFieldStyle(.roundedBorder)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        Text("Address (IP:port)")
                            .font(.caption)
                            .foregroundStyle(theme.sub)
                        TextField("143.244.153.24:7431", text: $address)
                            .font(.system(.body, design: .monospaced))
                            .textFieldStyle(.roundedBorder)
                    }

                    if let validationError {
                        Text(validationError)
                            .font(.footnote)
                            .foregroundStyle(theme.warn)
                    }

                    HStack(spacing: 12) {
                        Button("Attach") {
                            guard let cleanNode = Attach.node(nodeHex) else {
                                validationError = "Node keyhash must be 64 hex characters."
                                return
                            }
                            guard let cleanAddr = Attach.address(address) else {
                                validationError = "Address must be IPv4:port or [IPv6]:port."
                                return
                            }
                            validationError = nil
                            model.attachActive(nodeHex: cleanNode, address: cleanAddr)
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 10)
                        .background(theme.accent)
                        .foregroundStyle(theme.onAccent)
                        .clipShape(RoundedRectangle(cornerRadius: 8))

                        Button("Detach") {
                            model.detachActive()
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 10)
                        .background(theme.control)
                        .foregroundStyle(theme.ink)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                    }

                    Divider()

                    Text("Known nodes")
                        .font(.headline)
                        .foregroundStyle(theme.ink)
                    Text(Attach.roll(model.instances))
                        .font(.system(.footnote, design: .monospaced))
                        .foregroundStyle(theme.muted)
                }
                .padding(16)
            }
            .background(theme.ground)
        }
    }
}
#endif
