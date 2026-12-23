// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Ceremony bearer packet framing and reassembly (`wire-format.md` §14.3.1) —
// byte-for-byte compatible with Android `Bearer.kt`.

import Foundation

public protocol BearerLink: AnyObject, Sendable {
    /// Maximum bytes one packet may carry.
    var mtu: Int { get }
    /// Send one packet; returns `false` if the link refused it.
    func send(_ packet: Data) -> Bool
}

public enum Bearer {
    public static let messageBound = 24 * 1024 * 1024
    public static let entryCost = 64
    public static let messagesBound = 256
    public static let headerBytes = 4
    public static let phases = 16

    private static let flagLast: UInt8 = 1
    private static let flagEnd: UInt8 = 2

    /// Slice `messages` into 4-byte-headed packets for a link of `mtu` bytes.
    public static func packets(messages: [Data], mtu: Int, phase: Int = 0) -> [Data] {
        precondition(mtu > headerBytes, "an MTU of \(mtu) carries no payload")
        precondition(messages.count <= messagesBound, "too many messages")
        precondition((0..<phases).contains(phase), "a phase is one nibble")

        let room = mtu - headerBytes
        var out: [Data] = []
        for (m, message) in messages.enumerated() {
            let slices = max(1, (message.count + room - 1) / room)
            for s in 0..<slices {
                let from = s * room
                let to = min(message.count, from + room)
                let slice = message.subdata(in: from..<to)
                var packet = Data(capacity: headerBytes + slice.count)
                packet.append(UInt8(m))
                let lastSlice = (s == slices - 1)
                let lastMessage = (m == messages.count - 1)
                var flags: UInt8 = 0
                if lastSlice { flags |= flagLast }
                if lastSlice && lastMessage { flags |= flagEnd }
                packet.append(flags | UInt8((phase & 0x0f) << 4))
                packet.append(UInt8((s >> 8) & 0xff))
                packet.append(UInt8(s & 0xff))
                packet.append(slice)
                out.append(packet)
            }
        }
        return out
    }

    /// Move a whole carriage set over `link`. When `wipe` is true, every packet
    /// buffer is zeroed after transmission (e.g. for `CAPTURE_KEY`, design §7.5.2).
    @discardableResult
    public static func carry(
        link: BearerLink,
        messages: [Data],
        phase: Int = 0,
        wipe: Bool = false
    ) -> Bool {
        var pkts = packets(messages: messages, mtu: link.mtu, phase: phase)
        defer {
            if wipe {
                for i in pkts.indices {
                    pkts[i].resetBytes(in: 0..<pkts[i].count)
                }
            }
        }
        for p in pkts {
            if !link.send(p) { return false }
        }
        return true
    }

    /// Receiving side: packets in, ordered whole messages out, bounded at 24 MB.
    public final class Reassembly: @unchecked Sendable {
        private final class PhaseState {
            var slices: [Int: [Int: Data]] = [:]
            var last: [Int: Int] = [:]
            var end: Int?
        }

        private let lock = NSLock()
        private var phaseMap: [Int: PhaseState] = [:]
        private var held = 0

        public private(set) var taken = 0
        public private(set) var takenBytes = 0
        public private(set) var duplicates = 0

        public init() {}

        /// Accept one packet; returns `nil` if accepted or a refusal reason.
        public func take(_ packet: Data) -> String? {
            guard packet.count >= Bearer.headerBytes else {
                return "a packet shorter than its header"
            }
            let b0 = packet[packet.startIndex]
            let b1 = packet[packet.startIndex + 1]
            let b2 = packet[packet.startIndex + 2]
            let b3 = packet[packet.startIndex + 3]

            let m = Int(b0)
            let s = (Int(b2) << 8) | Int(b3)
            let last = (b1 & Bearer.flagLast) != 0
            let isEnd = (b1 & Bearer.flagEnd) != 0
            let phase = Int((b1 >> 4) & 0x0f)
            let slice = packet.subdata(in: Bearer.headerBytes..<packet.count)

            if slice.isEmpty && !last {
                return "an empty slice that ends nothing"
            }

            lock.lock()
            defer { lock.unlock() }

            let ph = phaseMap[phase] ?? {
                let p = PhaseState()
                phaseMap[phase] = p
                return p
            }()

            if let endSlice = ph.last[m] {
                if s > endSlice { return "a slice past the message's last" }
                if last && s != endSlice { return "a second last slice" }
            }

            if held + slice.count + Bearer.entryCost > Bearer.messageBound {
                return "more bytes than the bound allows"
            }

            var into = ph.slices[m] ?? [:]
            if into[s] == nil {
                into[s] = slice
                ph.slices[m] = into
                held += slice.count + Bearer.entryCost
                taken += 1
                takenBytes += slice.count
            } else {
                duplicates += 1
            }

            if last { ph.last[m] = s }
            if isEnd { ph.end = m }
            return nil
        }

        /// Return the complete ordered carriage set for `phase`, or `nil` if incomplete.
        public func carriage(phase: Int = 0) -> [Data]? {
            lock.lock()
            defer { lock.unlock() }
            guard let ph = phaseMap[phase], let lastMsg = ph.end else { return nil }
            return assembleLocked(ph: ph, count: lastMsg + 1)
        }

        /// Return the complete carriage set for an expected `count`, or `nil`.
        public func carriage(phase: Int, count: Int) -> [Data]? {
            guard count > 0 && count <= Bearer.messagesBound else { return nil }
            lock.lock()
            defer { lock.unlock() }
            guard let ph = phaseMap[phase] else { return nil }
            return assembleLocked(ph: ph, count: count)
        }

        /// Zero and drop all slices for `phase` (used after consuming `CAPTURE_KEY`).
        public func discard(phase: Int) {
            lock.lock()
            defer { lock.unlock() }
            guard let ph = phaseMap.removeValue(forKey: phase) else { return }
            for (_, slices) in ph.slices {
                for (_, var data) in slices {
                    held -= data.count + Bearer.entryCost
                    data.resetBytes(in: 0..<data.count)
                }
            }
        }

        private func assembleLocked(ph: PhaseState, count: Int) -> [Data]? {
            var out: [Data] = []
            out.reserveCapacity(count)
            for m in 0..<count {
                guard let endSlice = ph.last[m],
                      let into = ph.slices[m],
                      into.count == endSlice + 1 else {
                    return nil
                }
                var whole = Data()
                for s in 0...endSlice {
                    guard let slice = into[s] else { return nil }
                    whole.append(slice)
                }
                out.append(whole)
            }
            return out
        }
    }
}
