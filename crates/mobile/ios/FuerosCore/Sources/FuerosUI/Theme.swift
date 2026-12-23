// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import SwiftUI
import FuerosCore

public extension Color {
    /// Construct a SwiftUI `Color` from a `0xAARRGGBB` `UInt32` token.
    init(argb: UInt32) {
        let a = Double((argb >> 24) & 0xFF) / 255.0
        let r = Double((argb >> 16) & 0xFF) / 255.0
        let g = Double((argb >> 8) & 0xFF) / 255.0
        let b = Double(argb & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: a)
    }
}

public struct FuerosTheme: Sendable {
    public let mode: Palette.Mode
    public let scheme: Palette.Scheme
    public let set: Palette.ColorSet

    public init(mode: Palette.Mode = .dark, scheme: Palette.Scheme = .standard) {
        self.mode = mode
        self.scheme = scheme
        self.set = Palette.colors(for: mode)
    }

    public var ground: Color { Color(argb: set.ground) }
    public var chrome: Color { Color(argb: set.chrome) }
    public var sunken: Color { Color(argb: set.sunken) }
    public var control: Color { Color(argb: set.control) }
    public var ink: Color { Color(argb: set.ink) }
    public var muted: Color { Color(argb: set.muted) }
    public var sub: Color { Color(argb: set.sub) }
    public var rule: Color { Color(argb: set.rule) }
    public var accent: Color { Color(argb: set.accent) }
    public var onAccent: Color { Color(argb: set.onAccent) }
    public var warn: Color { Color(argb: set.warn) }
    public var avatar: Color { Color(argb: set.avatar) }

    public var rail: Color { Color(argb: Tokens.Rail.rail) }
    public var railOrb: Color { Color(argb: Tokens.Rail.orb) }
    public var railInk: Color { Color(argb: Tokens.Rail.ink) }
    public var railDivider: Color { Color(argb: Tokens.Rail.divider) }
    public var countBadge: Color { Color(argb: Tokens.Rail.count) }
    public var gold: Color { Color(argb: Tokens.Rail.gold) }
    public var crownGold: Color { Color(argb: Tokens.Rail.crownGold) }
    public var silver: Color { Color(argb: Tokens.Rail.silver) }
    public var alert: Color { Color(argb: Tokens.Rail.alert) }
    public var dangerGround: Color { Color(argb: Palette.dangerGround) }
    public var cautionGround: Color { Color(argb: Palette.cautionGround) }
}
#endif
