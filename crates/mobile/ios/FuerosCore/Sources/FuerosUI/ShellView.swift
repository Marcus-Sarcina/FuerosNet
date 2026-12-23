// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore

/// Top-level entry view switching between `FirstRunView` and `ShellView`.
public struct FuerosRootView: View {
    @Bindable var model: ShellModel

    public init(model: ShellModel) {
        self.model = model
    }

    public var body: some View {
        Group {
            if model.heldIdentities.isEmpty {
                FirstRunView(model: model, isAddingAnother: false)
            } else {
                ShellView(model: model)
            }
        }
        .sheet(isPresented: $model.presentingAddIdentity) {
            FirstRunView(model: model, isAddingAnother: true)
        }
        .preferredColorScheme(model.mode == .dark ? .dark : .light)
    }
}

/// Persistent side-rail + foot-bar shell matching `Chrome`.
public struct ShellView: View {
    @Bindable var model: ShellModel

    public init(model: ShellModel) {
        self.model = model
    }

    public var body: some View {
        let theme = model.theme
        let showChrome = Chrome.showsChrome(at: model.place)

        VStack(spacing: 0) {
            HStack(spacing: 0) {
                if showChrome {
                    railView(theme: theme)
                }
                contentView(theme: theme)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }

            if showChrome {
                footBar(theme: theme)
            }
        }
        .background(theme.ground.ignoresSafeArea())
    }

    @ViewBuilder
    private func railView(theme: FuerosTheme) -> some View {
        let rungs = Chrome.rail(unseenDirect: model.unseenDirect, subnets: [])
        ScrollView {
            VStack(spacing: 12) {
                ForEach(Array(rungs.enumerated()), id: \.offset) { _, rung in
                    switch rung {
                    case .direct(let unseen):
                        railOrb(
                            label: "DM",
                            badge: Chrome.badge(unseen),
                            color: theme.railOrb,
                            theme: theme
                        ) {
                            model.place = .direct
                        }
                    case .meet:
                        railOrb(
                            label: "+",
                            badge: nil,
                            color: Color(argb: model.activeId.flatMap { model.identityColours[$0] } ?? Tokens.Rail.orb),
                            theme: theme
                        ) {
                            model.place = .meet
                        }
                    case .divider:
                        Rectangle()
                            .fill(theme.railDivider)
                            .frame(width: 32, height: 1)
                            .padding(.vertical, 4)
                    case .subnet(let id, let alias, let unseen, _, let by):
                        railOrb(
                            label: Chrome.mark(alias: alias, id: id),
                            badge: Chrome.badge(unseen),
                            color: Color(argb: model.identityColours[by] ?? Tokens.Rail.orb),
                            theme: theme
                        ) {
                            model.place = .subnet(id: id)
                        }
                    case .secondPatron:
                        railOrb(
                            label: "!",
                            badge: nil,
                            color: theme.railOrb,
                            ink: theme.alert,
                            theme: theme
                        ) {
                            model.place = .meet
                        }
                    }
                }
            }
            .padding(.vertical, 14)
        }
        .frame(width: 64)
        .background(theme.rail)
    }

    @ViewBuilder
    private func railOrb(
        label: String,
        badge: String?,
        color: Color,
        ink: Color? = nil,
        theme: FuerosTheme,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            ZStack(alignment: .topTrailing) {
                Circle()
                    .fill(color)
                    .frame(width: 44, height: 44)
                    .overlay(
                        Text(label)
                            .font(.subheadline.bold())
                            .foregroundStyle(ink ?? theme.railInk)
                    )
                if let badge {
                    Text(badge)
                        .font(.caption2.bold())
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(theme.countBadge)
                        .foregroundStyle(theme.railInk)
                        .clipShape(Capsule())
                        .offset(x: 4, y: -4)
                }
            }
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func footBar(theme: FuerosTheme) -> some View {
        let active = model.activeHeld
        let foot = Chrome.foot(alias: active?.alias, me: active?.id ?? "")
        HStack {
            Menu {
                ForEach(model.heldIdentities, id: \.id) { held in
                    Button {
                        model.chooseActive(held.id)
                    } label: {
                        Text((held.id == model.activeId ? "● " : "") + Identities.label(held))
                    }
                }
                Divider()
                Button(Identities.anotherRowLabel) {
                    model.presentingAddIdentity = true
                }
            } label: {
                HStack(spacing: 8) {
                    Circle()
                        .fill(Color(argb: active.flatMap { model.identityColours[$0.id] } ?? Tokens.Rail.orb))
                        .frame(width: 12, height: 12)
                    Text(foot.name)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(theme.ink)
                }
            }

            Spacer()

            Button("Home") {
                model.place = .home
            }
            .font(.footnote)
            .foregroundStyle(theme.muted)

            Button("Options") {
                model.place = .options
            }
            .font(.footnote)
            .foregroundStyle(theme.accent)
            .padding(.leading, 12)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(theme.chrome)
    }

    @ViewBuilder
    private func contentView(theme: FuerosTheme) -> some View {
        switch model.place {
        case .home:
            homeView(theme: theme)
        case .direct:
            directListView(theme: theme)
        case .subnet(let id):
            VStack(spacing: 12) {
                Text("Subnet \(id.prefix(8))…")
                    .font(.title3.bold())
                    .foregroundStyle(theme.ink)
                Text("Connect to a serving node to sweep launchers and board threads.")
                    .font(.subheadline)
                    .foregroundStyle(theme.muted)
            }
            .padding()
        case .thread(let peerKey, _):
            if let by = model.activeId {
                ThreadView(model: model, by: by, peerKey: peerKey)
            }
        case .options:
            OptionsView(model: model)
        case .meet:
            VStack(spacing: 14) {
                Text("Proof-of-Presence Ceremony")
                    .font(.title3.bold())
                    .foregroundStyle(theme.ink)
                Text("Camera and BLE/optical ceremony transport wire in on iOS device builds.")
                    .font(.subheadline)
                    .foregroundStyle(theme.muted)
                    .multilineTextAlignment(.center)
                Button("Back") { model.navigateBack() }
                    .foregroundStyle(theme.accent)
            }
            .padding(24)
        case .subnetOptions(let id):
            VStack(spacing: 12) {
                Text("Subnet Options (\(id.prefix(8))…)")
                    .font(.headline)
                    .foregroundStyle(theme.ink)
                Button("Back") { model.navigateBack() }
            }
        case .resource(let node, let resource):
            let by = model.activeId ?? ""
            let origin = (try? ResourceFrame.origin(by: by, resource: resource)) ?? "http://invalid.localhost"
            ResourceWebView(
                origin: origin,
                htmlMarkup: "<p>Resource \(resource.prefix(8))… on \(node.prefix(8))…</p>",
                scriptAllowed: false
            )
        }
    }

    @ViewBuilder
    private func homeView(theme: FuerosTheme) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("Fueros")
                    .font(.title2.bold())
                    .foregroundStyle(theme.ink)
                Text(Attach.statusLine(model.statusLine))
                    .font(.footnote)
                    .foregroundStyle(theme.muted)
                if model.notices.isEmpty {
                    Text("No notices yet.")
                        .font(.subheadline)
                        .foregroundStyle(theme.sub)
                        .padding(.top, 8)
                } else {
                    ForEach(Array(model.notices.enumerated()), id: \.offset) { _, line in
                        Text(line)
                            .font(.subheadline)
                            .foregroundStyle(theme.ink)
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
        }
    }

    @ViewBuilder
    private func directListView(theme: FuerosTheme) -> some View {
        List {
            if model.threads.isEmpty {
                Text("No conversations yet.")
                    .foregroundStyle(theme.sub)
            } else {
                ForEach(model.threads, id: \.peerKey) { t in
                    Button {
                        model.openThread(by: t.by, peerKey: t.peerKey)
                    } label: {
                        HStack {
                            VStack(alignment: .leading) {
                                Text(t.peerName)
                                    .foregroundStyle(theme.ink)
                                Text(t.messages.last?.text ?? "")
                                    .font(.caption)
                                    .foregroundStyle(theme.muted)
                                    .lineLimit(1)
                            }
                            Spacer()
                            if let badge = Chrome.badge(t.unread) {
                                Text(badge)
                                    .font(.caption2.bold())
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(theme.countBadge)
                                    .foregroundStyle(theme.railInk)
                                    .clipShape(Capsule())
                            }
                        }
                    }
                }
            }
        }
    }
}
#endif
