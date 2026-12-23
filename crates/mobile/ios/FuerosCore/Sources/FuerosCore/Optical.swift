// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Optical QR channel encoding (`wire-format.md` §14.3.1) — RFC 9285 Base45
// matching Android `Optical.kt` byte-for-byte so QR codes encode in QR
// alphanumeric mode and interoperate directly between iOS and Android.

import Foundation

public enum Optical {
    /// RFC 9285 Base45 alphabet (exact QR alphanumeric character set).
    private static let alphabet = Array("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:".utf8)
    private static let decodeTable: [Int] = {
        var table = Array(repeating: -1, count: 128)
        for (i, b) in alphabet.enumerated() {
            table[Int(b)] = i
        }
        return table
    }()

    /// Quiet zone in modules on each side.
    public static let margin = 2

    /// Encode raw bytes as RFC 9285 Base45 text.
    public static func payload(_ bytes: Data) -> String {
        var out: [UInt8] = []
        out.reserveCapacity((bytes.count + 1) / 2 * 3)
        let raw = Array(bytes)
        var i = 0
        while i + 1 < raw.count {
            var n = (Int(raw[i]) << 8) | Int(raw[i + 1])
            out.append(alphabet[n % 45]); n /= 45
            out.append(alphabet[n % 45]); n /= 45
            out.append(alphabet[n])
            i += 2
        }
        if i < raw.count {
            var n = Int(raw[i])
            out.append(alphabet[n % 45]); n /= 45
            out.append(alphabet[n])
        }
        return String(decoding: out, as: UTF8.self)
    }

    /// Decode RFC 9285 Base45 text back to raw bytes, or `nil` if malformed.
    public static func bytes(_ payload: String) -> Data? {
        if payload.isEmpty { return Data() }
        let raw = Array(payload.utf8)
        let n = raw.count
        if n % 3 == 1 { return nil }

        var out = Data()
        out.reserveCapacity((n / 3) * 2 + (n % 3 == 2 ? 1 : 0))
        var i = 0
        while i < n {
            let take = min(3, n - i)
            var acc = 0
            var weight = 1
            for k in 0..<take {
                let b = Int(raw[i + k])
                guard b < 128 else { return nil }
                let val = decodeTable[b]
                guard val >= 0 else { return nil }
                acc += val * weight
                weight *= 45
            }
            if take == 3 {
                guard acc <= 0xffff else { return nil }
                out.append(UInt8((acc >> 8) & 0xff))
                out.append(UInt8(acc & 0xff))
            } else {
                guard acc <= 0xff else { return nil }
                out.append(UInt8(acc & 0xff))
            }
            i += take
        }
        return out
    }
}
