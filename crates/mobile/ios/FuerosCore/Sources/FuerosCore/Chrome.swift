// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Pure shell navigation chrome, rail ordering, subnet crowns, launchers, and
// date/time formatting — mirrors `crates/mobile/android/.../Chrome.kt`.

import Foundation
import FuerosBindings

public enum Chrome {
    public static let defaultReach = 2
    public static let maxReach = 24
    public static let bubbleShare = 0.28

    public enum Place: Equatable, Hashable, Sendable {
        case home
        case subnet(id: String)
        case direct
        case meet
        case options
        case subnetOptions(id: String)
        case thread(id: String, inSubnet: String?)
        case resource(node: String, resource: String)
    }

    public enum Crown: Equatable, Hashable, Sendable {
        case none
        case silver
        case gold
        case full
    }

    public enum Rung: Equatable, Hashable, Sendable {
        case direct(unseen: Int)
        case meet
        case divider
        case subnet(id: String, alias: String?, unseen: Int, crown: Crown, by: String = "")
        case secondPatron(by: String)
    }

    public struct Launcher: Equatable, Hashable, Sendable {
        public let node: String
        public let resource: String
        public let name: String
        public let unseen: Int
        public let icon: Data?

        public init(node: String, resource: String, name: String, unseen: Int, icon: Data? = nil) {
            self.node = node
            self.resource = resource
            self.name = name
            self.unseen = unseen
            self.icon = icon
        }
    }

    /// Whether the persistent side rail and foot bar are drawn.
    public static func showsChrome(at place: Place) -> Bool {
        switch place {
        case .home, .subnet, .direct:
            return true
        case .meet, .options, .subnetOptions, .thread, .resource:
            return false
        }
    }

    public static func showsBack(at place: Place) -> Bool {
        !showsChrome(at: place)
    }

    public static func crown(root: Bool, `operator`: Bool, hasSubordinate: Bool) -> Crown {
        if root { return .full }
        if `operator` { return .gold }
        if hasSubordinate { return .silver }
        return .none
    }

    public static func rail(
        unseenDirect: Int,
        subnets: [Rung],
        suggestSecondPatronFor: String? = nil
    ) -> [Rung] {
        var out: [Rung] = [.direct(unseen: unseenDirect), .meet]
        if !subnets.isEmpty || suggestSecondPatronFor != nullString {
            out.append(.divider)
        }
        var placed = false
        for s in subnets {
            out.append(s)
            if !placed, let target = suggestSecondPatronFor, case .subnet(_, _, _, _, let by) = s,
               by == target || by.isEmpty {
                out.append(.secondPatron(by: target))
                placed = true
            }
        }
        if !placed, let target = suggestSecondPatronFor {
            out.append(.secondPatron(by: target))
        }
        return out
    }

    private static let nullString: String? = nil

    /// Two-letter orb mark from alias, or 4 hex chars of keyhash when unnamed.
    public static func mark(alias: String?, id: String) -> String {
        let name = alias?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if name.isEmpty { return String(id.prefix(4)) }
        let words = name.split(separator: " ").filter { !$0.isEmpty }
        if words.count >= 2 {
            let a = words[0].prefix(1).uppercased()
            let b = words[1].prefix(1).uppercased()
            return a + b
        }
        let two = String(name.prefix(2))
        guard let first = two.first else { return String(id.prefix(4)) }
        return String(first).uppercased() + two.dropFirst()
    }

    public static func said(_ rung: Rung) -> String {
        switch rung {
        case .direct(let unseen):
            return "Direct messages" + unseenSuffix(unseen)
        case .meet:
            return "Meet somebody"
        case .divider:
            return ""
        case .subnet(let id, let alias, let unseen, let crown, _):
            let who = alias ?? "subnet \(id.prefix(8))"
            let standing: String
            switch crown {
            case .full: standing = ", you are its root"
            case .gold: standing = ", you run a node here"
            case .silver: standing = ", you have a subordinate here"
            case .none: standing = ""
            }
            return who + standing + unseenSuffix(unseen)
        case .secondPatron:
            return "Single patron warning, consider a second adoption"
        }
    }

    private static func unseenSuffix(_ n: Int) -> String {
        if n <= 0 { return "" }
        if n == 1 { return ", 1 unseen" }
        return ", \(n) unseen"
    }

    /// Suggest a second patron only when standing under exactly one patron (PRD-04).
    public static func suggestingSecondPatron(patrons: Int) -> Bool {
        patrons == 1
    }

    public static func launchers(offered: [Resource], node: String) -> [Launcher] {
        offered
            .filter { Hex.encode($0.node) == node }
            .map {
                Launcher(
                    node: Hex.encode($0.node),
                    resource: Hex.encode($0.resource),
                    name: $0.instance,
                    unseen: Int($0.waiting),
                    icon: $0.icon
                )
            }
            .sorted { $0.name.lowercased() < $1.name.lowercased() }
    }

    public static func unseen(moved: Bool, launchers: [Launcher], board: Int = 0) -> Int {
        (moved ? 1 : 0) + launchers.reduce(0) { $0 + $1.unseen } + board
    }

    public static func boardKey(by: String, subnet: String) -> String {
        "\(by):\(subnet)"
    }

    public static func boardUnread(_ threads: [BoardThread]) -> Int {
        threads.reduce(0) { $0 + Int($1.unread) }
    }

    public static func reach(up: Int, down: Int) -> String {
        "+\(up)/-\(down)"
    }

    public static func step(level: Int, by delta: Int) -> Int {
        min(max(level + delta, 0), maxReach)
    }

    public static func ago(now: Int64, then: Int64) -> String {
        let s = max(0, now - then)
        if s < 90 { return "just now" }
        if s < 5400 { return "\((s + 59) / 60) min ago" }
        if s < 129_600 { return "\(s / 3600) h ago" }
        return "\(s / 86_400) d ago"
    }

    public static func writer(held: String?, carried: String?, key: String) -> String {
        held ?? carried ?? "\(key.prefix(8))…"
    }

    public static func badge(_ n: Int) -> String? {
        if n <= 0 { return nil }
        if n > 99 { return "99+" }
        return String(n)
    }

    public static func standing(offset: Int?) -> String? {
        guard let offset else { return nil }
        return offset > 0 ? "+\(offset)" : "\(offset)"
    }

    public static func subnetHeader(patronAlias: String?, subnetAlias: String?, subnetId: String) -> String {
        let sub: String
        if let sa = subnetAlias, !sa.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            sub = sa
        } else {
            sub = "subnet \(subnetId.prefix(8))…"
        }
        guard let pat = patronAlias, !pat.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return sub
        }
        return "\(pat)'s \(sub)"
    }

    public static func memberRole(inLine: Bool, offset: Int?) -> String {
        if inLine && offset == -1 { return "direct subordinate" }
        if inLine && (offset ?? 0) < -1 { return "downline" }
        if inLine && offset == 1 { return "patron" }
        if inLine && (offset ?? 0) > 1 { return "upline" }
        return "member"
    }

    public static func memberSortKey(inLine: Bool, offset: Int?) -> Int {
        if inLine && (offset ?? 0) < 0 { return 0 }
        if inLine && (offset ?? 0) > 0 { return 1 }
        return 2
    }

    public static func adoptionDate(unixSec: Int64, timeZone: TimeZone = .current) -> String {
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "en_US_POSIX")
        fmt.timeZone = timeZone
        fmt.dateFormat = "MMM dd, yyyy"
        return fmt.string(from: Date(timeIntervalSince1970: TimeInterval(unixSec)))
    }

    public static func dayKey(unixSec: Int64, timeZone: TimeZone = .current) -> Int {
        guard unixSec > 0 else { return 0 }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = timeZone
        let c = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: TimeInterval(unixSec)))
        return (c.year ?? 0) * 10_000 + (c.month ?? 0) * 100 + (c.day ?? 0)
    }

    public static func dateDividerLabel(unixSec: Int64, nowSec: Int64, timeZone: TimeZone = .current) -> String {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = timeZone
        let target = Date(timeIntervalSince1970: TimeInterval(unixSec))
        let now = Date(timeIntervalSince1970: TimeInterval(nowSec))
        if cal.isDate(target, inSameDayAs: now) { return "Today" }
        if let yesterday = cal.date(byAdding: .day, value: -1, to: now),
           cal.isDate(target, inSameDayAs: yesterday) {
            return "Yesterday"
        }
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "en_US_POSIX")
        fmt.timeZone = timeZone
        let sameYear = cal.component(.year, from: target) == cal.component(.year, from: now)
        fmt.dateFormat = sameYear ? "MMM d" : "MMM d, yyyy"
        return fmt.string(from: target)
    }

    public static func timeLabel(unixSec: Int64, timeZone: TimeZone = .current) -> String {
        guard unixSec > 0 else { return "" }
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "en_US_POSIX")
        fmt.timeZone = timeZone
        fmt.dateFormat = "h:mm a"
        return fmt.string(from: Date(timeIntervalSince1970: TimeInterval(unixSec)))
    }

    public static func clientSinceLine(
        patronAlias: String,
        subnetAlias: String,
        adoptedAtSec: Int64,
        timeZone: TimeZone = .current
    ) -> String {
        if adoptedAtSec > 0 {
            return "You are a client of \(patronAlias) in \(subnetAlias) since \(adoptionDate(unixSec: adoptedAtSec, timeZone: timeZone))"
        }
        return "You are a client of \(patronAlias) in \(subnetAlias)"
    }

    public static func rotationPrompt(patronAlias: String, subnetAlias: String) -> String {
        "Have \(patronAlias) scan to begin a rotation meeting.\n" +
        "ONLY \(patronAlias) can perform an identity rotation for you in \(subnetAlias)."
    }

    public static func foot(alias: String?, me: String) -> (name: String, hint: String) {
        let name: String
        if let a = alias, !a.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            name = a
        } else {
            name = "\(me.prefix(12))…"
        }
        return (name, "home")
    }
}
