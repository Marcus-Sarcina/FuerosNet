// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Custom `WKURLSchemeHandler` (`fueros-res://`) that carries every load and
// fetch from a framed resource directly through `Participant.requestResource`
// with zero loopback sockets (`light-client-requirements.md` §8; PRD-12).

#if canImport(WebKit)
import Foundation
@preconcurrency import WebKit
import FuerosCore
import FuerosBindings

/// Handles `fueros-res://` requests inside a `WKWebView` resource frame by
/// forwarding them through `Participant.requestResource(node:resource:message:)`.
@MainActor
public final class ResourceSchemeHandler: NSObject, WKURLSchemeHandler {
    public static let scheme = "fueros-res"

    private let gateway: FuerosGateway
    private let by: String
    private let nodeBytes: Data
    private let resourceBytes: Data
    private let onUtilityAsk: (@Sendable (ResourceAnswer) -> Void)?
    private var cancelled: Set<ObjectIdentifier> = []

    public init(
        gateway: FuerosGateway,
        by: String,
        nodeBytes: Data,
        resourceBytes: Data,
        onUtilityAsk: (@Sendable (ResourceAnswer) -> Void)? = nil
    ) {
        self.gateway = gateway
        self.by = by
        self.nodeBytes = nodeBytes
        self.resourceBytes = resourceBytes
        self.onUtilityAsk = onUtilityAsk
    }

    public func webView(_ webView: WKWebView, start urlSchemeTask: any WKURLSchemeTask) {
        let request = urlSchemeTask.request
        let method = (request.httpMethod ?? "GET").uppercased()
        guard let url = request.url else {
            finish(task: urlSchemeTask, status: 400, mime: "text/plain", body: Data("missing url".utf8))
            return
        }
        let path = url.path.isEmpty ? "/" : url.path + (url.query.map { "?\($0)" } ?? "")
        if let refused = ResourceFrame.refused(method: method, path: path) {
            finish(task: urlSchemeTask, status: 403, mime: "text/plain", body: Data(refused.utf8))
            return
        }
        let body = request.httpBody ?? Data()
        if UInt64(body.count) > ResourceFrame.maxBodyBytes {
            finish(task: urlSchemeTask, status: 413, mime: "text/plain", body: Data("body exceeds bound".utf8))
            return
        }
        guard let participant = gateway.store.participant(for: by) else {
            finish(task: urlSchemeTask, status: 503, mime: "text/plain", body: Data("kernel not running".utf8))
            return
        }

        var head = "\(method) \(path) HTTP/1.1\r\n"
        if let ct = request.value(forHTTPHeaderField: "Content-Type") {
            head += "Content-Type: \(ct)\r\n"
        }
        if !body.isEmpty {
            head += "Content-Length: \(body.count)\r\n"
        }
        head += "\r\n"
        var wireMut = Data(head.utf8)
        wireMut.append(body)
        let wire = wireMut

        let nodeBytes = self.nodeBytes
        let resourceBytes = self.resourceBytes
        let onAsk = self.onUtilityAsk
        let taskKey = ObjectIdentifier(urlSchemeTask)

        Task {
            let outcome: (status: Int, mime: String, body: Data) = await Task.detached(priority: .userInitiated) {
                do {
                    let answer = try participant.requestResource(
                        node: nodeBytes,
                        resource: resourceBytes,
                        message: wire
                    )
                    if answer.ask != nil {
                        onAsk?(answer)
                    }
                    if let page = answer.page {
                        let status = ResourceFrame.engineStatus(http: Int(page.httpStatus))
                        let mime = page.media ?? "application/octet-stream"
                        let payload: Data
                        if mime == "text/html", let text = String(data: page.body, encoding: .utf8) {
                            payload = Data(ResourceFrame.styled(text).utf8)
                        } else {
                            payload = page.body
                        }
                        return (status, mime, payload)
                    }
                    return (502, "text/plain", Data("no page returned".utf8))
                } catch {
                    return (502, "text/plain", Data("\(error)".utf8))
                }
            }.value

            if self.cancelled.remove(taskKey) != nil { return }
            self.finish(task: urlSchemeTask, status: outcome.status, mime: outcome.mime, body: outcome.body)
        }
    }

    public func webView(_ webView: WKWebView, stop urlSchemeTask: any WKURLSchemeTask) {
        cancelled.insert(ObjectIdentifier(urlSchemeTask))
    }

    private func finish(task: any WKURLSchemeTask, status: Int, mime: String, body: Data) {
        guard let url = task.request.url,
              let response = HTTPURLResponse(
                url: url,
                statusCode: status,
                httpVersion: "HTTP/1.1",
                headerFields: [
                    "Content-Type": mime,
                    "Content-Length": "\(body.count)",
                ]
              ) else {
            return
        }
        task.didReceive(response)
        task.didReceive(body)
        task.didFinish()
    }
}
#endif
