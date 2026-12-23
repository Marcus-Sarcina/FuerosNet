// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// At-rest key custody (`light-client-requirements.md` §9): wraps the kernel's
// 32-byte storage key and the shell's own small secrets (seeds, rotation
// marks, identity index) under a 256-bit AES-GCM key kept in the Apple
// Keychain (`ThisDeviceOnly`, never backed up or synced to iCloud).

import CryptoKit
import Foundation
import Security

/// Wraps and unwraps small shell secrets under a device-bound at-rest key.
public protocol KeyCustodian: Sendable {
    /// Encrypt `plaintext` under the at-rest key (`nonce(12) || ciphertext || tag(16)`).
    func seal(_ plaintext: Data) throws -> Data

    /// Decrypt a blob produced by `seal(_:)`, or `nil` if malformed or wrong key.
    func unseal(_ ciphertext: Data) -> Data?

    /// Destroy the at-rest key so any surviving wrapped blobs become unreadable.
    func wipe() throws
}

public enum CustodyError: Error, LocalizedError, Sendable {
    case keychainFailure(OSStatus)
    case emptyRandomness

    public var errorDescription: String? {
        switch self {
        case .keychainFailure(let status):
            return "Apple Keychain error (\(status))"
        case .emptyRandomness:
            return "System randomness failed to produce key bytes"
        }
    }
}

/// Production custodian storing a 256-bit AES-GCM wrapping key in the Apple
/// Keychain with `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`.
public final class KeychainCustodian: KeyCustodian, @unchecked Sendable {
    public static let defaultService = "com.comptus.fueros.custody"
    public static let defaultAccount = "fueros.kernel.at-rest"

    private let service: String
    private let account: String
    private let lock = NSLock()

    public init(service: String = defaultService, account: String = defaultAccount) {
        self.service = service
        self.account = account
    }

    public func seal(_ plaintext: Data) throws -> Data {
        let key = try atRestKey()
        let box = try AES.GCM.seal(plaintext, using: key)
        guard let combined = box.combined else {
            throw CustodyError.emptyRandomness
        }
        return combined
    }

    public func unseal(_ ciphertext: Data) -> Data? {
        guard ciphertext.count > 12 + 16 else { return nil }
        guard let key = try? atRestKey() else { return nil }
        guard let box = try? AES.GCM.SealedBox(combined: ciphertext) else { return nil }
        return try? AES.GCM.open(box, using: key)
    }

    public func wipe() throws {
        lock.lock()
        defer { lock.unlock() }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let status = SecItemDelete(query as CFDictionary)
        if status != errSecSuccess && status != errSecItemNotFound {
            throw CustodyError.keychainFailure(status)
        }
    }

    private func atRestKey() throws -> SymmetricKey {
        lock.lock()
        defer { lock.unlock() }

        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let readStatus = SecItemCopyMatching(query as CFDictionary, &item)
        if readStatus == errSecSuccess, let raw = item as? Data, raw.count == 32 {
            return SymmetricKey(data: raw)
        }
        if readStatus != errSecItemNotFound {
            throw CustodyError.keychainFailure(readStatus)
        }

        let fresh = SymmetricKey(size: .bits256)
        let raw = fresh.withUnsafeBytes { Data($0) }
        let addQuery: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecValueData as String: raw,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
        if addStatus != errSecSuccess {
            throw CustodyError.keychainFailure(addStatus)
        }
        return fresh
    }
}

/// In-memory AES-256-GCM custodian using the exact same `AES.GCM.SealedBox`
/// wire format as `KeychainCustodian`. Used by headless host tests where no
/// unlocked macOS login keychain is present.
public final class EphemeralCustodian: KeyCustodian, @unchecked Sendable {
    private let lock = NSLock()
    private var key: SymmetricKey

    public init(key: SymmetricKey = SymmetricKey(size: .bits256)) {
        self.key = key
    }

    public func seal(_ plaintext: Data) throws -> Data {
        lock.lock()
        let current = key
        lock.unlock()
        let box = try AES.GCM.seal(plaintext, using: current)
        guard let combined = box.combined else {
            throw CustodyError.emptyRandomness
        }
        return combined
    }

    public func unseal(_ ciphertext: Data) -> Data? {
        guard ciphertext.count > 12 + 16 else { return nil }
        lock.lock()
        let current = key
        lock.unlock()
        guard let box = try? AES.GCM.SealedBox(combined: ciphertext) else { return nil }
        return try? AES.GCM.open(box, using: current)
    }

    public func wipe() throws {
        lock.lock()
        key = SymmetricKey(size: .bits256)
        lock.unlock()
    }
}
