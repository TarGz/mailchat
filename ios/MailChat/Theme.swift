import SwiftUI

extension Color {
    init(hex: UInt32) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }
}

/// The Mac app's colours, light and dark, as the iPhone mockup gives them.
struct Palette {
    var paper, card, ink, muted, faint, soft, rust, rustBg, pill, pillInk, green, greenBg, blue, blueBg, red, redBg, amber: Color
    /// Secondary row text (the mailbox menu's rows that aren't chosen).
    var sub: Color
    /// Time and "Original" under a dark (own) bubble.
    var bubbleMeta: Color
    /// The fifth avatar colour.
    var purple: Color
    var dark: Bool

    /// Sender circles: one of these, picked from the name.
    var avatars: [Color] { [blue, rust, amber, green, purple] }
    /// The layer under a menu or a sheet.
    var dim: Color { Color.black.opacity(dark ? 0.5 : 0.28) }

    static func make(dark: Bool, paper: Color) -> Palette {
        dark
            ? Palette(paper: paper, card: Color(hex: 0x1C1C1F), ink: Color(hex: 0xF2F2F4), muted: Color(hex: 0x9A9AA0), faint: Color(hex: 0x3A3A40),
                      soft: Color(hex: 0x2A2A2F), rust: Color(hex: 0xD97A5C), rustBg: Color(hex: 0x452A22), pill: Color(hex: 0xF2F2F4), pillInk: Color(hex: 0x1C1C1E),
                      green: Color(hex: 0x6FB88A), greenBg: Color(hex: 0x22382B), blue: Color(hex: 0x7C93F0), blueBg: Color(hex: 0x232B4A),
                      red: Color(hex: 0xE5675B), redBg: Color(hex: 0x47231F), amber: Color(hex: 0xE0A21E),
                      sub: Color(hex: 0xB8B8BE), bubbleMeta: Color(hex: 0x55555A), purple: Color(hex: 0xA48AD0), dark: true)
            : Palette(paper: paper, card: .white, ink: Color(hex: 0x1C1C1F), muted: Color(hex: 0x8A8A8E), faint: Color(hex: 0xE7E7E3),
                      soft: Color(hex: 0xEEEEEA), rust: Color(hex: 0xB05237), rustBg: Color(hex: 0xFAEAE4), pill: Color(hex: 0x1C1C1E), pillInk: .white,
                      green: Color(hex: 0x2E7D4F), greenBg: Color(hex: 0xE3F2E8), blue: Color(hex: 0x3455D8), blueBg: Color(hex: 0xE6EBFA),
                      red: Color(hex: 0xC8392E), redBg: Color(hex: 0xFAE4E1), amber: Color(hex: 0xD9822B),
                      sub: Color(hex: 0x55555A), bubbleMeta: Color(hex: 0xB8B8BB), purple: Color(hex: 0x8A6BB8), dark: false)
    }
}

private struct PalKey: EnvironmentKey {
    static let defaultValue: Palette = .make(dark: false, paper: Color(hex: 0xF5F4F0))
}

extension EnvironmentValues {
    var pal: Palette {
        get { self[PalKey.self] }
        set { self[PalKey.self] = newValue }
    }
}

enum AppearanceMode: String, CaseIterable { case auto, light, dark }

/// Settings → Appearance: follow the iPhone or not, and the light and dark backgrounds (the Mac's).
@MainActor @Observable
final class Appearance {
    static let lights: [(String, UInt32)] = [("Paper", 0xF5F4F0), ("Sand", 0xF0EADF), ("Light Gray", 0xEFEFF1)]
    static let darks: [(String, UInt32)] = [("Graphite", 0x26272B), ("Black", 0x0F0F11)]

    var mode: AppearanceMode { didSet { UserDefaults.standard.set(mode.rawValue, forKey: "look.mode") } }
    var light: String { didSet { UserDefaults.standard.set(light, forKey: "look.light") } }
    var dark: String { didSet { UserDefaults.standard.set(dark, forKey: "look.dark") } }

    init() {
        let d = UserDefaults.standard
        mode = AppearanceMode(rawValue: d.string(forKey: "look.mode") ?? "") ?? .auto
        light = d.string(forKey: "look.light") ?? "Paper"
        dark = d.string(forKey: "look.dark") ?? "Graphite"
    }

    var scheme: ColorScheme? { mode == .auto ? nil : (mode == .dark ? .dark : .light) }

    var label: String { mode == .auto ? "Automatic" : (mode == .light ? light : dark) }

    func palette(_ system: ColorScheme) -> Palette {
        let isDark = mode == .dark || (mode == .auto && system == .dark)
        let hex = isDark ? (Self.darks.first { $0.0 == dark }?.1 ?? 0x26272B) : (Self.lights.first { $0.0 == light }?.1 ?? 0xF5F4F0)
        return .make(dark: isDark, paper: Color(hex: hex))
    }
}

/// A white (or dark) round button floating on the paper, as on the prototype.
struct RoundButton: View {
    @Environment(\.pal) private var pal
    let icon: String
    var dark = false
    var size: CGFloat = 44
    var on = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: size * 0.4, weight: .medium))
                .foregroundStyle(dark ? pal.pillInk : (on ? pal.amber : pal.ink))
                .frame(width: size, height: size)
                .background(dark ? pal.pill : pal.card, in: Circle())
                .cardShadow(pal)
        }
        .buttonStyle(Press())
    }
}

/// The dark pill button (Reply, Send, Mark all as read).
struct PillButton: View {
    @Environment(\.pal) private var pal
    let title: String
    var icon: String?
    var height: CGFloat = 56
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if let icon { Image(systemName: icon) }
                Text(title).fontWeight(.semibold)
            }
            .font(.system(size: 16.5))
            .foregroundStyle(pal.pillInk)
            .frame(maxWidth: .infinity, minHeight: height)
            .background(pal.pill, in: Capsule())
        }
        .buttonStyle(Press())
    }
}

struct Press: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.95 : 1)
            .animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}

extension View {
    /// The soft shadow under cards and floating buttons.
    func cardShadow(_ pal: Palette) -> some View {
        shadow(color: .black.opacity(pal.dark ? 0.35 : 0.07), radius: 7, y: 2)
    }

    /// The deeper shadow under a menu card that floats over the page.
    func menuShadow(_ pal: Palette) -> some View {
        shadow(color: .black.opacity(pal.dark ? 0.5 : 0.14), radius: 15, y: 10)
    }
}
