// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

import CryptoKit
import Foundation
import FuerosBindings

/// An identity as BIP-39 words, and the words back as an identity
/// (`light-client-requirements.md` §9; mirrors Android `Identity.kt`).
///
/// The 24-word phrase encodes 32 bytes of master entropy with an 8-bit
/// SHA-256 checksum. Deriving the kernel's 64-byte seeds delegates directly
/// to `rhtn_ffi.deriveIdentitySeeds` (`rhtn-crypto::kdf` HKDF-SHA256) so
/// iOS, Android, and desktop derive identical seeds to the bit.
public enum Identity {
    public static let wordsCount = 24
    public static let entropyBytes = 32
    public static let listCount = 2048
    public static let seedBytes = 64
    public static let aliasBytes = 64

    public enum Read: Equatable, Sendable {
        case entropy(Data)
        case refused(String)
    }

    /// Encode 32 bytes of entropy into 24 BIP-39 words.
    public static func phrase(entropy: Data, words: [String]) -> [String] {
        precondition(entropy.count == entropyBytes, "entropy is \(entropyBytes) bytes")
        precondition(words.count == listCount, "a wordlist is \(listCount) words")

        let digest = SHA256.hash(data: entropy)
        let check = digest.withUnsafeBytes { $0[0] }

        var allBytes = [UInt8](entropy)
        allBytes.append(check) // 264 bits = 24 * 11

        var result: [String] = []
        result.reserveCapacity(wordsCount)
        for i in 0..<wordsCount {
            let bitStart = i * 11
            var idx = 0
            for b in 0..<11 {
                let bitPos = bitStart + b
                let byte = allBytes[bitPos / 8]
                let bit = (byte >> (7 - (bitPos % 8))) & 1
                idx = (idx << 1) | Int(bit)
            }
            result.append(words[idx])
        }
        return result
    }

    /// Decode 24 BIP-39 words back into 32 bytes of entropy, naming the exact
    /// fault when refused.
    public static func entropy(typed: [String], words: [String]) -> Read {
        precondition(words.count == listCount, "a wordlist is \(listCount) words")

        var index: [String: Int] = Dictionary(minimumCapacity: listCount)
        for (i, w) in words.enumerated() {
            index[w] = i
        }

        let given = typed
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
            .filter { !$0.isEmpty }

        if given.count != wordsCount {
            return .refused("a phrase is \(wordsCount) words; that is \(given.count)")
        }

        var unknown: [String] = []
        var indices: [Int] = []
        indices.reserveCapacity(wordsCount)
        for (i, w) in given.enumerated() {
            if let idx = index[w] {
                indices.append(idx)
            } else {
                unknown.append("\(i + 1): \(w)")
            }
        }
        if !unknown.isEmpty {
            return .refused("not on the list — \(unknown.joined(separator: ", "))")
        }

        var allBytes = [UInt8](repeating: 0, count: entropyBytes + 1)
        for (i, idx) in indices.enumerated() {
            let bitStart = i * 11
            for b in 0..<11 {
                let bit = UInt8((idx >> (10 - b)) & 1)
                let bitPos = bitStart + b
                allBytes[bitPos / 8] |= bit << (7 - (bitPos % 8))
            }
        }

        let entropyData = Data(allBytes.prefix(entropyBytes))
        let expectedCheck = SHA256.hash(data: entropyData).withUnsafeBytes { $0[0] }
        if allBytes[entropyBytes] != expectedCheck {
            return .refused("the words do not check: one of them is wrong, or two are swapped")
        }
        return .entropy(entropyData)
    }

    /// Derive the kernel's 64-byte seeds from 32-byte master entropy through
    /// `rhtn-ffi` (`rhtn-crypto::kdf` HKDF-SHA256).
    public static func seeds(master: Data) throws -> Data {
        precondition(master.count == entropyBytes, "a master is \(entropyBytes) bytes")
        return try deriveIdentitySeeds(master: master)
    }

    /// Validate a display alias (1..=64 UTF-8 bytes; `wire-format.md` §7.11).
    public static func aliasRefusal(_ name: String) -> String? {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return "A name, so people have something to call you."
        }
        let count = trimmed.utf8.count
        if count > aliasBytes {
            return "A name is at most \(aliasBytes) bytes; that is \(count)."
        }
        return nil
    }

    /// Load the bundled BIP-39 English wordlist (2048 words).
    public static func bundledWordlist() throws -> [String] {
        guard let url = Bundle.module.url(
            forResource: "english",
            withExtension: "txt",
            subdirectory: "bip39"
        ) else {
            throw NSError(
                domain: "FuerosCore.Identity",
                code: 1,
                userInfo: [NSLocalizedDescriptionKey: "bundled BIP-39 wordlist missing"]
            )
        }
        let contents = try String(contentsOf: url, encoding: .utf8)
        return contents
            .split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }
}
