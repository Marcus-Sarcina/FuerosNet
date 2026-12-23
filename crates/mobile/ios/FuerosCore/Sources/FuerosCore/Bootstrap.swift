// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Bootstrap QR payload codec (v1 & v2) — mirrors
// `crates/mobile/android/.../Bootstrap.kt`.
//
// Version 2: `2, kind, peering, me(32), subnet(32, zeros where none),
// aliasLen(1), alias, subnetAliasLen(1), subnetAlias`.

import Foundation

public enum Bootstrap {
    public static let v1: UInt8 = 1
    public static let v2: UInt8 = 2
    private static let zeroSubnet = String(repeating: "0", count: 64)

    public struct Read: Equatable, Sendable {
        public let me: String
        public let kind: Int
        public let peering: Bool
        public let subnet: String?
        public let alias: String?
        public let subnetAlias: String?

        public init(
            me: String,
            kind: Int,
            peering: Bool,
            subnet: String?,
            alias: String?,
            subnetAlias: String?
        ) {
            self.me = me
            self.kind = kind
            self.peering = peering
            self.subnet = subnet
            self.alias = alias
            self.subnetAlias = subnetAlias
        }
    }

    public static func encode(
        me: Data,
        kind: Int,
        peering: Bool,
        subnetHex: String? = nil,
        ownAlias: String? = nil,
        subnetAlias: String? = nil
    ) -> Data {
        precondition(me.count == 32, "me must be 32 bytes")
        precondition((0...2).contains(kind), "kind must be 0..=2")
        let subnetBytes: Data
        if let subnetHex, subnetHex.count == 64, let raw = Hex.decode(subnetHex), raw.count == 32 {
            subnetBytes = raw
        } else {
            subnetBytes = Data(repeating: 0, count: 32)
        }
        let aliasBytes = Data((ownAlias ?? "").utf8.prefix(64))
        let subnetAliasBytes = Data((subnetAlias ?? "").utf8.prefix(64))

        var out = Data()
        out.append(v2)
        out.append(UInt8(kind))
        out.append(peering ? 1 : 0)
        out.append(me)
        out.append(subnetBytes)
        out.append(UInt8(aliasBytes.count))
        out.append(aliasBytes)
        out.append(UInt8(subnetAliasBytes.count))
        out.append(subnetAliasBytes)
        return out
    }

    public static func decode(_ bytes: Data) -> Read? {
        guard bytes.count >= 35 else { return nil }
        let kind = Int(bytes[bytes.startIndex + 1])
        guard (0...2).contains(kind) else { return nil }
        let peering = bytes[bytes.startIndex + 2] == 1
        let me = Hex.encode(bytes.subdata(in: 3..<35))

        switch bytes[bytes.startIndex] {
        case v1:
            guard bytes.count == 35 else { return nil }
            return Read(me: me, kind: kind, peering: peering, subnet: nil, alias: nil, subnetAlias: nil)
        case v2:
            guard bytes.count >= 69 else { return nil }
            let subnetRaw = Hex.encode(bytes.subdata(in: 35..<67))
            let subnet = (subnetRaw == zeroSubnet) ? nil : subnetRaw
            var at = 67
            guard let alias = readString(bytes, at: at) else { return nil }
            at += 1 + alias.utf8.count
            guard let subnetAlias = readString(bytes, at: at) else { return nil }
            at += 1 + subnetAlias.utf8.count
            guard at == bytes.count else { return nil }
            return Read(
                me: me,
                kind: kind,
                peering: peering,
                subnet: subnet,
                alias: alias.isEmpty ? nil : alias,
                subnetAlias: subnetAlias.isEmpty ? nil : subnetAlias
            )
        default:
            return nil
        }
    }

    private static func readString(_ bytes: Data, at: Int) -> String? {
        guard at < bytes.count else { return nil }
        let n = Int(bytes[bytes.startIndex + at])
        guard n <= 64, at + 1 + n <= bytes.count else { return nil }
        let slice = bytes.subdata(in: (at + 1)..<(at + 1 + n))
        return String(data: slice, encoding: .utf8)
    }
}
