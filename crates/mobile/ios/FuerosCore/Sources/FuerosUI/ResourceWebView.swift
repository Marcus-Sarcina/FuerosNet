// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Isolated `WKWebView` resource frame (`light-client-requirements.md` §8;
// PRD-12, RSC-58). Gives the resource application the entire screen area
// (no header bar), enforces `ResourceFrame.resourceGoing(origin:going:)` on
// every navigation, and prepends the shared `rhtn_shell` base stylesheet.

#if canImport(SwiftUI) && canImport(WebKit)
import SwiftUI
import WebKit
import FuerosCore
import FuerosBindings

public struct ResourceWebView: View {
    public let origin: String
    public let htmlMarkup: String
    public let scriptAllowed: Bool

    public init(origin: String, htmlMarkup: String, scriptAllowed: Bool = false) {
        self.origin = origin
        self.htmlMarkup = htmlMarkup
        self.scriptAllowed = scriptAllowed
    }

    public var body: some View {
        PlatformWebView(
            origin: origin,
            styledHTML: ResourceFrame.styled(htmlMarkup),
            scriptAllowed: scriptAllowed
        )
        .ignoresSafeArea(.container, edges: .bottom)
    }
}

public final class ResourceFrameCoordinator: NSObject, WKNavigationDelegate {
    private let origin: String

    init(origin: String) {
        self.origin = origin
    }

    public func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void
    ) {
        guard let url = navigationAction.request.url else {
            decisionHandler(.cancel)
            return
        }
        let going = url.absoluteString
        if going == "about:blank" {
            decisionHandler(.allow)
            return
        }
        switch ResourceFrame.resourceGoing(origin: origin, going: going) {
        case .inside:
            decisionHandler(.allow)
        case .act, .refuse:
            decisionHandler(.cancel)
        }
    }
}

#if canImport(UIKit)
import UIKit

private struct PlatformWebView: UIViewRepresentable {
    let origin: String
    let styledHTML: String
    let scriptAllowed: Bool

    func makeCoordinator() -> ResourceFrameCoordinator {
        ResourceFrameCoordinator(origin: origin)
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = scriptAllowed
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        web.loadHTMLString(styledHTML, baseURL: URL(string: origin))
        return web
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {}
}
#elseif canImport(AppKit)
import AppKit

private struct PlatformWebView: NSViewRepresentable {
    let origin: String
    let styledHTML: String
    let scriptAllowed: Bool

    func makeCoordinator() -> ResourceFrameCoordinator {
        ResourceFrameCoordinator(origin: origin)
    }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = scriptAllowed
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        web.loadHTMLString(styledHTML, baseURL: URL(string: origin))
        return web
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {}
}
#endif
#endif
