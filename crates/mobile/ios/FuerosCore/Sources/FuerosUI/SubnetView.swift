// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore
import FuerosBindings

/// Subnet view showing resource launchers and board threads.
public struct SubnetView: View {
    @Bindable var model: ShellModel
    public let subnetId: String

    @State private var showingComposer = false
    @State private var draftTitle = ""
    @State private var draftBody = ""
    @State private var reachUp = Chrome.defaultReach
    @State private var reachDown = Chrome.defaultReach
    @State private var postError: String?

    public init(model: ShellModel, subnetId: String) {
        self.model = model
        self.subnetId = subnetId
    }

    public var body: some View {
        let theme = model.theme
        let owner = model.subnetOwner(for: subnetId)
        let by = owner?.by ?? model.activeId ?? ""
        let launchers = model.launchers(for: by, subnetId: subnetId)
        let threads = model.boardThreads(for: by, subnetId: subnetId)
        let nowSec = Int64(Date().timeIntervalSince1970)

        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    Text(Chrome.subnetHeader(
                        patronAlias: nil,
                        subnetAlias: owner?.row.alias,
                        subnetId: subnetId
                    ))
                    .font(.title2.bold())
                    .foregroundStyle(theme.ink)
                    Spacer()
                    Button("New post") {
                        showingComposer = true
                    }
                    .font(.footnote.weight(.semibold))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .background(theme.accent)
                    .foregroundStyle(theme.onAccent)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                }

                if !launchers.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Applications")
                            .font(.headline)
                            .foregroundStyle(theme.ink)
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 120))], spacing: 10) {
                            ForEach(launchers, id: \.resource) { item in
                                Button {
                                    model.place = .resource(node: item.node, resource: item.resource)
                                } label: {
                                    VStack(spacing: 6) {
                                        Text(Chrome.mark(alias: item.name, id: item.resource))
                                            .font(.title3.bold())
                                            .foregroundStyle(theme.railInk)
                                            .frame(width: 44, height: 44)
                                            .background(theme.railOrb)
                                            .clipShape(Circle())
                                        Text(item.name)
                                            .font(.caption)
                                            .foregroundStyle(theme.ink)
                                            .lineLimit(1)
                                    }
                                    .frame(maxWidth: .infinity)
                                    .padding(10)
                                    .background(theme.sunken)
                                    .clipShape(RoundedRectangle(cornerRadius: 10))
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }

                Rectangle()
                    .fill(theme.crownGold)
                    .frame(height: 1)

                VStack(alignment: .leading, spacing: 10) {
                    Text("Board")
                        .font(.headline)
                        .foregroundStyle(theme.ink)
                    if threads.isEmpty {
                        Text("No board threads yet.")
                            .font(.subheadline)
                            .foregroundStyle(theme.sub)
                    } else {
                        ForEach(threads, id: \.id) { thread in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(thread.title ?? "Thread started outside your reach")
                                    .font(.subheadline.weight(.semibold))
                                    .foregroundStyle(theme.ink)
                                let posts = thread.posts == 1 ? "1 post" : "\(thread.posts) posts"
                                Text("\(posts) · \(Chrome.ago(now: nowSec, then: Int64(thread.latest)))")
                                    .font(.caption)
                                    .foregroundStyle(theme.muted)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(12)
                            .background(theme.sunken)
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                        }
                    }
                }
            }
            .padding(16)
        }
        .background(theme.ground)
        .sheet(isPresented: $showingComposer) {
            VStack(alignment: .leading, spacing: 14) {
                Text("New Board Thread")
                    .font(.headline)
                TextField("Title", text: $draftTitle)
                    .textFieldStyle(.roundedBorder)
                TextEditor(text: $draftBody)
                    .frame(minHeight: 100)
                HStack {
                    Text("Reach: \(Chrome.reach(up: reachUp, down: reachDown))")
                        .font(.caption.monospaced())
                    Spacer()
                    Stepper("Up", value: $reachUp, in: 0...Chrome.maxReach)
                        .labelsHidden()
                    Stepper("Down", value: $reachDown, in: 0...Chrome.maxReach)
                        .labelsHidden()
                }
                if let postError {
                    Text(postError).font(.caption).foregroundStyle(theme.warn)
                }
                HStack {
                    Button("Cancel") { showingComposer = false }
                    Spacer()
                    Button("Post") {
                        model.postBoardThread(
                            by: by,
                            subnetId: subnetId,
                            up: reachUp,
                            down: reachDown,
                            title: draftTitle,
                            text: draftBody
                        ) { err in
                            if let err {
                                postError = err
                            } else {
                                draftTitle = ""
                                draftBody = ""
                                postError = nil
                                showingComposer = false
                            }
                        }
                    }
                }
            }
            .padding(20)
        }
    }
}
#endif
