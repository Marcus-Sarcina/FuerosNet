// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore
import FuerosBindings

/// Operator management screen (`light-client-requirements.md` §10):
/// host-control SSH public key, administered instances, and upkeep status.
public struct OperatorView: View {
    @Bindable var model: ShellModel

    public init(model: ShellModel) {
        self.model = model
    }

    public var body: some View {
        let theme = model.theme
        let activeId = model.activeId ?? ""
        let pubKey = model.gateway.hostControlPublicKey(by: activeId)
        let instances = model.gateway.operatorInstances(by: activeId)
        let unassigned = model.gateway.isUnassigned(by: activeId)

        VStack(spacing: 0) {
            HStack {
                Button {
                    model.presentingOperator = false
                } label: {
                    Image(systemName: "chevron.left")
                        .foregroundStyle(theme.ink)
                }
                Text("Operator")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Spacer()
            }
            .padding()
            .background(theme.chrome)

            List {
                Section("Subnet Root Status") {
                    Text(unassigned
                         ? "This identity does not root a subnet yet. Nodes enrolled now stay unassigned until you adopt a subordinate."
                         : "This identity roots a subnet and can assign instances directly.")
                        .font(.footnote)
                        .foregroundStyle(theme.muted)
                }

                Section("Host-Control SSH Public Key") {
                    Text(pubKey ?? "unavailable")
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(theme.ink)
                        .textSelection(.enabled)
                }

                Section("Administered Instances (\(instances.count))") {
                    if instances.isEmpty {
                        Text("No infrastructure nodes recorded for this identity yet.")
                            .font(.footnote)
                            .foregroundStyle(theme.sub)
                    } else {
                        ForEach(instances, id: \.at) { inst in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(inst.label.isEmpty ? inst.at : inst.label)
                                    .font(.subheadline.weight(.semibold))
                                    .foregroundStyle(theme.ink)
                                Text(inst.at)
                                    .font(.caption.monospaced())
                                    .foregroundStyle(theme.muted)
                                if let subnet = inst.subnet, !subnet.isEmpty {
                                    Text("subnet \(subnet.prefix(12))…")
                                        .font(.caption2.monospaced())
                                        .foregroundStyle(theme.sub)
                                } else {
                                    Text("unassigned")
                                        .font(.caption2)
                                        .foregroundStyle(theme.warn)
                                }
                            }
                        }
                    }
                }
            }
        }
        .background(theme.ground)
    }
}
#endif
