// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import CoreImage.CIFilterBuiltins
import FuerosCore

/// Proof-of-Presence ceremony flow UI (`design §7.1`, screens sheet D).
public struct MeetView: View {
    @Bindable var model: ShellModel

    @State private var adopt: MeetFlow.Adopt = .none
    @State private var peering = false
    @State private var flow: MeetFlow?
    @State private var currentStep: MeetFlow.Step = .intent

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
                Text("Meet Somebody")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Spacer()
            }
            .padding()
            .background(theme.chrome)

            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    switch currentStep {
                    case .intent:
                        intentView(theme: theme)
                    case .brief:
                        briefView(theme: theme)
                    case .optical, .window:
                        handsOffView(theme: theme)
                    case .review, .done:
                        reviewView(theme: theme)
                    case .aborted(let reason):
                        Text("Ceremony stopped: \(reason)")
                            .foregroundStyle(theme.warn)
                    }
                }
                .padding(20)
            }
            .background(theme.ground)
        }
    }

    @ViewBuilder
    private func intentView(theme: FuerosTheme) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Choose the purpose of this meeting:")
                .font(.headline)
                .foregroundStyle(theme.ink)

            Picker("Transaction", selection: $adopt) {
                Text("Regular meeting").tag(MeetFlow.Adopt.none)
                Text("Adopt as patron").tag(MeetFlow.Adopt.patron)
                Text("Join as client").tag(MeetFlow.Adopt.client)
            }
            .pickerStyle(.segmented)

            Toggle("Include backup peering", isOn: $peering)
                .foregroundStyle(theme.ink)

            if let active = model.activeHeld,
               let meBytes = Hex.decode(active.id), meBytes.count == 32 {
                let payload = Bootstrap.encode(
                    me: meBytes,
                    kind: adopt.rawValue,
                    peering: peering,
                    ownAlias: active.alias
                )
                if let qr = makeQRImage(from: payload) {
                    VStack(spacing: 8) {
                        qr
                            .interpolation(.none)
                            .resizable()
                            .scaledToFit()
                            .frame(width: 220, height: 220)
                            .padding(12)
                            .background(Color.white)
                            .clipShape(RoundedRectangle(cornerRadius: 12))
                        Text("Have the other person scan this bootstrap code.")
                            .font(.caption)
                            .foregroundStyle(theme.muted)
                    }
                    .frame(maxWidth: .infinity)
                }
            }

            Button("Continue to Brief") {
                guard let by = model.activeId else { return }
                let created = MeetFlow(by: by, role: .initiator, kind: MeetFlow.Kind(adopt: adopt, peering: peering))
                created.advanceToBrief()
                flow = created
                currentStep = created.step
            }
            .frame(maxWidth: .infinity)
            .padding()
            .background(theme.accent)
            .foregroundStyle(theme.onAccent)
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }

    @ViewBuilder
    private func briefView(theme: FuerosTheme) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Before you begin")
                .font(.title3.bold())
                .foregroundStyle(theme.ink)
            Text("Both devices will exchange optical anchors and capture sealed presence frames for \(flow?.retentionYears ?? 2) years. After you accept, hold the phone facing the other person hands-off.")
                .font(.subheadline)
                .foregroundStyle(theme.muted)

            HStack {
                Button("Cancel") {
                    flow?.abort(reason: "cancelled at brief")
                    currentStep = .intent
                }
                .foregroundStyle(theme.muted)
                Spacer()
                Button("Accept & Begin") {
                    flow?.acceptBrief()
                    currentStep = flow?.step ?? .optical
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
    private func handsOffView(theme: FuerosTheme) -> some View {
        VStack(spacing: 16) {
            ProgressView()
            Text(currentStep == .optical ? "Exchanging optical anchors…" : "Ceremony window in progress…")
                .font(.headline)
                .foregroundStyle(theme.ink)
            Text("Keep both devices facing each other. BLE carriage and front-camera capture run hands-off on iOS hardware.")
                .font(.footnote)
                .foregroundStyle(theme.muted)
                .multilineTextAlignment(.center)
            Button("Stop") {
                flow?.abort(reason: "stopped by user")
                currentStep = flow?.step ?? .aborted(reason: "stopped")
            }
            .foregroundStyle(theme.warn)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 24)
    }

    @ViewBuilder
    private func reviewView(theme: FuerosTheme) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Meeting complete")
                .font(.title3.bold())
                .foregroundStyle(theme.ink)
            Text("Counterparty: \(flow?.counterpartyName ?? "unknown")")
                .foregroundStyle(theme.muted)
            Button("Done") {
                model.navigateBack()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(theme.accent)
            .foregroundStyle(theme.onAccent)
            .clipShape(RoundedRectangle(cornerRadius: 8))
        }
    }

    private func makeQRImage(from data: Data) -> Image? {
        let context = CIContext()
        let filter = CIFilter.qrCodeGenerator()
        filter.message = data
        filter.correctionLevel = "M"
        guard let output = filter.outputImage,
              let cgImage = context.createCGImage(output, from: output.extent) else {
            return nil
        }
        return Image(decorative: cgImage, scale: 1.0, orientation: .up)
    }
}
#endif
