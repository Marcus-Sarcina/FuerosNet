// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Pure node-attach validation and formatting (`light-client-requirements.md` §4)
// — mirrors `crates/mobile/android/.../Attach.kt`.

import Foundation
import FuerosBindings

public enum Attach {
    public static let keyChars = 64

    public static func statusLine(_ status: String) -> String {
        let line = status.split(separator: "\n", maxSplits: 1).first.map(String.init) ?? status
        return "\(line)   ·   \(hint(line))"
    }

    public static func hint(_ line: String) -> String {
        if line.hasPrefix("detached") || line.hasPrefix("lost") {
            return "tap to attach"
        }
        if line.hasPrefix("starting") {
            return "starting…"
        }
        return "tap to change"
    }

    /// Normalise a 32-byte node keyhash: trim, strip optional `0x`, spaces,
    /// and colons, lower-case, and verify 64 hex characters.
    public static func node(_ text: String) -> String? {
        var t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.hasPrefix("0x") || t.hasPrefix("0X") {
            t.removeFirst(2)
        }
        t = t.filter { $0 != " " && $0 != ":" }.lowercased()
        guard t.utf8.count == keyChars else { return nil }
        let valid = t.utf8.allSatisfy { ($0 >= 0x30 && $0 <= 0x39) || ($0 >= 0x61 && $0 <= 0x66) }
        return valid ? t : nil
    }

    /// Validate an IPv4 or bracketed IPv6 `host:port` socket address.
    /// Rejects hostnames since the kernel resolves nothing.
    public static func address(_ text: String) -> String? {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let cut = t.lastIndex(of: ":"), cut > t.startIndex, cut < t.index(before: t.endIndex) else {
            return nil
        }
        let host = String(t[..<cut])
        let portStr = String(t[t.index(after: cut)...])
        guard let port = Int(portStr), (1...65535).contains(port) else { return nil }

        if host.hasPrefix("[") {
            guard host.hasSuffix("]"), host.count >= 4 else { return nil }
            let inner = host.dropFirst().dropLast()
            let valid = inner.utf8.allSatisfy { b in
                (b >= 0x30 && b <= 0x39) ||
                (b >= 0x41 && b <= 0x46) ||
                (b >= 0x61 && b <= 0x66) ||
                b == 0x3a || b == 0x2e
            }
            return valid ? t : nil
        }

        let quads = host.split(separator: ".", omittingEmptySubsequences: false)
        guard quads.count == 4 else { return nil }
        for q in quads {
            guard !q.isEmpty, let v = Int(q), (0...255).contains(v) else { return nil }
        }
        return t
    }

    public static func line(_ instance: Instance) -> String {
        let prefix = Hex.encode(instance.keyhash).prefix(16)
        let addrs = instance.addresses.isEmpty ? "no address held" : instance.addresses.joined(separator: " ")
        return "\(prefix)…  \(addrs)"
    }

    public static func roll(_ known: [Instance]) -> String {
        if known.isEmpty {
            return "No node's record has reached this device yet. One arrives with an invitation, " +
                "or with the node this device's own operator launched."
        }
        return known.map(line).joined(separator: "\n")
    }
}
