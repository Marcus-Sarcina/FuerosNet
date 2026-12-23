// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

import Foundation

/// Lowercase hexadecimal encoding and strict decoding (matching Android `Hex.kt`).
public enum Hex {
    private static let digits = Array("0123456789abcdef".utf8)

    public static func encode(_ data: Data) -> String {
        var out = [UInt8]()
        out.reserveCapacity(data.count * 2)
        for b in data {
            out.append(digits[Int(b >> 4)])
            out.append(digits[Int(b & 0x0f)])
        }
        return String(decoding: out, as: UTF8.self)
    }

    public static func decode(_ hex: String) -> Data? {
        let bytes = Array(hex.utf8)
        guard bytes.count % 2 == 0 else { return nil }
        var out = Data(capacity: bytes.count / 2)
        var i = 0
        while i < bytes.count {
            guard let hi = nibble(bytes[i]), let lo = nibble(bytes[i + 1]) else {
                return nil
            }
            out.append((hi << 4) | lo)
            i += 2
        }
        return out
    }

    private static func nibble(_ c: UInt8) -> UInt8? {
        switch c {
        case UInt8(ascii: "0")...UInt8(ascii: "9"):
            return c - UInt8(ascii: "0")
        case UInt8(ascii: "a")...UInt8(ascii: "f"):
            return 10 + (c - UInt8(ascii: "a"))
        case UInt8(ascii: "A")...UInt8(ascii: "F"):
            return 10 + (c - UInt8(ascii: "A"))
        default:
            return nil
        }
    }
}
