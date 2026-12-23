// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Apple platform implementation of `rhtn_ffi::Platform` — mirrors
// `crates/mobile/android/.../AndroidShell.kt`.
//
// Storage is scoped per identity under `<root>/kernel/<scope?>` so multiple
// identities on one device never overwrite each other's archive. Writes land
// atomically via per-write temporary files + `fsync` + `rename`.

import Foundation
import Security
import FuerosBindings

/// Hooks injected by the UI layer (camera frames, operator consent prompts,
/// notice delivery, and field-test diagnostics).
public struct ShellHooks: Sendable {
    public var capture: @Sendable (Ask) -> Data
    public var probe: @Sendable () -> Data
    public var ask: @Sendable (String) -> Bool
    public var told: @Sendable (Told) -> Void
    public var diag: @Sendable (String) -> Void

    public init(
        capture: @escaping @Sendable (Ask) -> Data = { _ in Data() },
        probe: @escaping @Sendable () -> Data = { Data() },
        ask: @escaping @Sendable (String) -> Bool = { _ in false },
        told: @escaping @Sendable (Told) -> Void = { _ in },
        diag: @escaping @Sendable (String) -> Void = { _ in }
    ) {
        self.capture = capture
        self.probe = probe
        self.ask = ask
        self.told = told
        self.diag = diag
    }
}

/// Platform backing one identity scope (or the device-level top scope when
/// `scope == nil`). Conforms to all 8 UniFFI `rhtn_ffi` callback protocols.
public final class AppleShell:
    Camera, Clock, Random, Operator, Notices, Storage, Custody, Diagnostics,
    @unchecked Sendable
{
    public static let kernelDirName = "kernel"
    private static let custodyFileName = "custody"

    public let rootURL: URL
    public let scope: String?
    public let dirURL: URL
    public let custodian: KeyCustodian
    private let hooks: ShellHooks
    private let fm = FileManager.default

    public init(
        rootURL: URL,
        scope: String? = nil,
        custodian: KeyCustodian = KeychainCustodian(),
        hooks: ShellHooks = ShellHooks()
    ) {
        self.rootURL = rootURL
        self.scope = scope
        let base = rootURL.appendingPathComponent(Self.kernelDirName, isDirectory: true)
        self.dirURL = scope.map { base.appendingPathComponent($0, isDirectory: true) } ?? base
        self.custodian = custodian
        self.hooks = hooks
        try? fm.createDirectory(at: self.dirURL, withIntermediateDirectories: true)
    }

    // MARK: - Platform builder

    /// Build the `rhtn_ffi.Platform` handle handed to `Participant.start` / `rotating`.
    public func makePlatform(
        yunet: Data = Data(),
        sface: Data = Data(),
        frameWidth: UInt32 = 640,
        frameHeight: UInt32 = 480
    ) -> Platform {
        Platform(
            camera: self,
            clock: self,
            random: self,
            operator: self,
            notices: self,
            storage: self,
            custody: self,
            diagnostics: self,
            yunet: yunet,
            sface: sface,
            frameWidth: frameWidth,
            frameHeight: frameHeight
        )
    }

    // MARK: - Camera

    public func capture(ask: Ask) -> Data {
        hooks.capture(ask)
    }

    public func probe() -> Data {
        hooks.probe()
    }

    // MARK: - Clock

    public func nowMs() -> UInt64 {
        UInt64(max(0, Int64(Date().timeIntervalSince1970 * 1000.0)))
    }

    public func waitMs(ms: UInt64) {
        Thread.sleep(forTimeInterval: Double(ms) / 1000.0)
    }

    // MARK: - Random

    public func fill(n: UInt32) -> Data {
        let count = Int(n)
        if count == 0 { return Data() }
        var bytes = Data(count: count)
        let status = bytes.withUnsafeMutableBytes { buf -> OSStatus in
            guard let base = buf.baseAddress else { return errSecParam }
            return SecRandomCopyBytes(kSecRandomDefault, count, base)
        }
        // Short measure is refused by the kernel; return empty on failure.
        return status == errSecSuccess ? bytes : Data()
    }

    // MARK: - Operator & Notices & Diagnostics

    public func ask(question: String) -> Bool {
        hooks.ask(question)
    }

    public func told(notice: Told) {
        hooks.told(notice)
    }

    public func event(line: String) {
        hooks.diag(line)
    }

    // MARK: - Custody (`light-client-requirements.md` §9)

    public func key() -> Data? {
        guard let k = unseal(name: Self.custodyFileName), k.count == 32 else { return nil }
        return k
    }

    public func keep(key: Data) -> Bool {
        guard key.count == 32 else { return false }
        return seal(name: Self.custodyFileName, bytes: key)
    }

    public func unsealed() -> Bool {
        false
    }

    // MARK: - Storage (atomic writes, append, ranged reads)

    public func read(name: String) -> Data? {
        let url = fileURL(for: name)
        guard let whole = try? Data(contentsOf: url) else { return nil }
        return whole
    }

    public func write(name: String, bytes: Data) -> Bool {
        land(name: name, bytes: bytes)
    }

    public func append(name: String, bytes: Data) -> Bool {
        let url = fileURL(for: name)
        do {
            try fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            if !fm.fileExists(atPath: url.path) {
                fm.createFile(atPath: url.path, contents: nil)
            }
            let fh = try FileHandle(forWritingTo: url)
            defer { try? fh.close() }
            try fh.seekToEnd()
            try fh.write(contentsOf: bytes)
            try fh.synchronize()
            return true
        } catch {
            return false
        }
    }

    public func size(name: String) -> UInt64 {
        let url = fileURL(for: name)
        guard let attrs = try? fm.attributesOfItem(atPath: url.path),
              let size = attrs[.size] as? NSNumber else {
            return 0
        }
        return size.uint64Value
    }

    public func readAt(name: String, at: UInt64, len: UInt32) -> Data? {
        let url = fileURL(for: name)
        let total = size(name: name)
        let end = at.addingReportingOverflow(UInt64(len))
        if end.overflow || end.partialValue > total { return nil }
        if len == 0 { return Data() }
        do {
            let fh = try FileHandle(forReadingFrom: url)
            defer { try? fh.close() }
            try fh.seek(toOffset: at)
            guard let data = try fh.read(upToCount: Int(len)), data.count == Int(len) else {
                return nil
            }
            return data
        } catch {
            return nil
        }
    }

    // MARK: - Shell secret sealing (`seeds`, rotation marks, `identities` index)

    public func seal(name: String, bytes: Data) -> Bool {
        guard let wrapped = try? custodian.seal(bytes) else { return false }
        return land(name: name, bytes: wrapped)
    }

    public func unseal(name: String) -> Data? {
        let url = fileURL(for: name)
        guard let whole = try? Data(contentsOf: url) else { return nil }
        return custodian.unseal(whole)
    }

    @discardableResult
    public func forget(name: String) -> Bool {
        let url = fileURL(for: name)
        guard fm.fileExists(atPath: url.path) else { return true }
        do {
            try fm.removeItem(at: url)
            return true
        } catch {
            return false
        }
    }

    // MARK: - Internals

    private func fileURL(for name: String) -> URL {
        dirURL.appendingPathComponent(name, isDirectory: false)
    }

    /// Atomic write: unique sibling temp file, `fsync`, then `rename`.
    private func land(name: String, bytes: Data) -> Bool {
        let target = fileURL(for: name)
        let parent = target.deletingLastPathComponent()
        let tmp = parent.appendingPathComponent(".\(target.lastPathComponent).\(UUID().uuidString).tmp")
        do {
            try fm.createDirectory(at: parent, withIntermediateDirectories: true)
            let fd = open(tmp.path, O_WRONLY | O_CREAT | O_TRUNC, 0o600)
            guard fd >= 0 else { return false }
            var writeOK = true
            bytes.withUnsafeBytes { buf in
                guard let base = buf.baseAddress else { return }
                var written = 0
                while written < buf.count {
                    let n = Darwin.write(fd, base.advanced(by: written), buf.count - written)
                    if n <= 0 {
                        writeOK = false
                        break
                    }
                    written += n
                }
            }
            let syncOK = writeOK && (fsync(fd) == 0)
            close(fd)
            guard syncOK else {
                try? fm.removeItem(at: tmp)
                return false
            }
            guard Darwin.rename(tmp.path, target.path) == 0 else {
                try? fm.removeItem(at: tmp)
                return false
            }
            return true
        } catch {
            try? fm.removeItem(at: tmp)
            return false
        }
    }
}
