// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Framed resource page policy & origin isolation (`light-client-requirements.md` §8;
// PRD-12, RSC-58) — mirrors `ResourcePage.kt` and `Frames.kt`, delegating every
// policy verdict to `rhtn_shell::frame`.

import Foundation
import FuerosBindings

/// Policy and origin helpers for framed resource pages and node admin pages.
/// Named `ResourceFrame` to avoid shadowing `rhtn_model.ResourcePage`.
public enum ResourceFrame {
    /// Host suffix for per-resource synthetic origins (same-origin with itself,
    /// unresolvable on any network, isolated per identity + resource).
    public static func host(by: String, resource: String) throws -> String {
        try frameLabel(by: by, resource: resource) + ".localhost"
    }

    public static func origin(by: String, resource: String) throws -> String {
        try "http://\(host(by: by, resource: resource))"
    }

    /// The shared FuerosNet base stylesheet (`rhtn_shell::frame`).
    public static var sheet: String { frameSheet() }

    /// The page as the frame loads it: base stylesheet prepended before
    /// unaltered resource markup.
    public static func styled(_ markup: String) -> String {
        frameStyled(markup: markup)
    }

    public static func provenance(resource: String, node: String) -> String {
        frameProvenance(resource: resource, node: node)
    }

    public static func says(script: Bool) -> String {
        frameSays(script: script)
    }

    public static var scriptAsks: String { frameScriptAsks() }

    public static func delivery(status: UInt64) -> String {
        frameDelivery(status: status)
    }

    public static func asking(_ ask: UtilityAsk) -> String {
        frameAsking(a: ask)
    }

    public static func showing(_ answer: ResourceAnswer?) -> Showing {
        frameShowing(answer: answer)
    }

    /// Whether a page's script runs: `nil` when the person has not been asked yet.
    public static func runs(page: ResourcePage, allowed: Bool?) -> Bool? {
        frameRuns(page: page, allowed: allowed)
    }

    public static func said(_ page: ResourcePage) -> String {
        frameSaid(page: page)
    }

    public static func nodeGoing(origin: String, going: String, bounced: Bool) -> FrameGoing {
        frameNodeGoing(origin: origin, going: going, bounced: bounced)
    }

    public static func resourceGoing(origin: String, going: String) -> FrameGoing {
        frameResourceGoing(origin: origin, going: going)
    }

    public static func engineStatus(http: Int) -> Int {
        Int(frameEngineStatus(http: UInt32(max(0, http))))
    }

    public static func refused(method: String, path: String) -> String? {
        frameRefused(method: method, path: path)
    }

    public static var maxBodyBytes: UInt64 { frameMaxBody() }
}

/// Persists per-resource script execution consent (`true`/`false`, or `nil`
/// before the person has been asked).
public final class ScriptConsentStore: @unchecked Sendable {
    private let defaults: UserDefaults
    private let prefix: String
    private let lock = NSLock()

    public init(defaults: UserDefaults = .standard, prefix: String = "fueros.resource.script.") {
        self.defaults = defaults
        self.prefix = prefix
    }

    public func isAllowed(resource: String) -> Bool? {
        lock.lock()
        defer { lock.unlock() }
        let key = prefix + resource
        guard defaults.object(forKey: key) != nil else { return nil }
        return defaults.bool(forKey: key)
    }

    public func setAllowed(_ allowed: Bool, for resource: String) {
        lock.lock()
        defer { lock.unlock() }
        defaults.set(allowed, forKey: prefix + resource)
    }

    public func forget(resource: String) {
        lock.lock()
        defer { lock.unlock() }
        defaults.removeObject(forKey: prefix + resource)
    }
}
