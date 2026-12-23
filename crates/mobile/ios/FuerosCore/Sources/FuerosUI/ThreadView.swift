// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore

public struct ThreadView: View {
    @Bindable var model: ShellModel
    let by: String
    let peerKey: String

    @State private var draft = ""

    public init(model: ShellModel, by: String, peerKey: String) {
        self.model = model
        self.by = by
        self.peerKey = peerKey
    }

    public var body: some View {
        let theme = model.theme
        let thread = model.gateway.front.thread(by: by, peerKey: peerKey)
        let nowSec = Int64(Date().timeIntervalSince1970)

        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Button {
                    model.closeThread(by: by, peerKey: peerKey)
                } label: {
                    Image(systemName: "chevron.left")
                        .foregroundStyle(theme.ink)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(thread?.peerName ?? String(peerKey.prefix(8)))
                        .font(.headline)
                        .foregroundStyle(theme.ink)
                    Text(thread?.direct == true ? "direct" : "via serving node")
                        .font(.caption)
                        .foregroundStyle(theme.muted)
                }
                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .background(theme.chrome)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    if let thread {
                        ForEach(Array(thread.messages.enumerated()), id: \.element.id) { idx, msg in
                            let prevDay = idx > 0 ? Chrome.dayKey(unixSec: thread.messages[idx - 1].atSec) : 0
                            let curDay = Chrome.dayKey(unixSec: msg.atSec)
                            if curDay != 0 && curDay != prevDay {
                                HStack {
                                    Spacer()
                                    Text(Chrome.dateDividerLabel(unixSec: msg.atSec, nowSec: nowSec))
                                        .font(.caption)
                                        .foregroundStyle(theme.sub)
                                        .padding(.vertical, 4)
                                    Spacer()
                                }
                            }
                            messageBubble(msg: msg, theme: theme)
                        }
                    }
                }
                .padding(16)
            }
            .background(theme.ground)

            HStack(spacing: 8) {
                TextField("Message", text: $draft)
                    .textFieldStyle(.roundedBorder)
                Button("Send") {
                    let text = draft
                    draft = ""
                    model.sendDirect(by: by, peerKey: peerKey, text: text)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
                .background(theme.accent)
                .foregroundStyle(theme.onAccent)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }
            .padding(12)
            .background(theme.chrome)
        }
    }

    @ViewBuilder
    private func messageBubble(msg: Front.Message, theme: FuerosTheme) -> some View {
        HStack {
            if msg.mine { Spacer(minLength: 40) }
            VStack(alignment: msg.mine ? .trailing : .leading, spacing: 4) {
                Text(msg.text)
                    .foregroundStyle(theme.ink)
                HStack(spacing: 6) {
                    let ts = Chrome.timeLabel(unixSec: msg.atSec)
                    if !ts.isEmpty {
                        Text(ts)
                            .font(.caption2)
                            .foregroundStyle(theme.sub)
                    }
                    if msg.mine {
                        switch msg.delivery {
                        case .sending:
                            Text("sending…").font(.caption2).foregroundStyle(theme.sub)
                        case .sent:
                            Text("sent").font(.caption2).foregroundStyle(theme.sub)
                        case .unsent:
                            Text("unsent: \(msg.reason ?? "refused")")
                                .font(.caption2)
                                .foregroundStyle(theme.warn)
                        }
                    }
                }
            }
            .padding(10)
            .background(msg.mine ? theme.control : theme.sunken)
            .clipShape(RoundedRectangle(cornerRadius: 10))
            if !msg.mine { Spacer(minLength: 40) }
        }
    }
}
#endif
