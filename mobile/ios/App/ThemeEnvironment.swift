import SwiftUI
import PebrelCore

extension Color {
    init(rgb: RGB, opacity: Double = 1.0) {
        self.init(.sRGB, red: rgb.red, green: rgb.green, blue: rgb.blue, opacity: opacity)
    }
}

private struct PaletteEnvironmentKey: EnvironmentKey {
    static let defaultValue: Palette = Palette(
        shell: RGB(red: 234, green: 242, blue: 238),
        background: RGB(red: 248, green: 252, blue: 249),
        foreground: RGB(red: 38, green: 60, blue: 51),
        muted: RGB(red: 88, green: 115, blue: 101),
        accent: RGB(red: 40, green: 116, blue: 94),
        selected: RGB(red: 220, green: 235, blue: 226),
        line: RGB(red: 208, green: 224, blue: 214),
        red: RGB(red: 163, green: 66, blue: 72),
        green: RGB(red: 40, green: 116, blue: 94),
        yellow: RGB(red: 136, green: 98, blue: 31),
        blue: RGB(red: 48, green: 101, blue: 146),
        purple: RGB(red: 119, green: 86, blue: 155),
        cyan: RGB(red: 36, green: 119, blue: 130),
        ansi: Array(repeating: RGB(packed: 0x263C33), count: 16)
    )
}

extension EnvironmentValues {
    var pebrelPalette: Palette {
        get { self[PaletteEnvironmentKey.self] }
        set { self[PaletteEnvironmentKey.self] = newValue }
    }
}

extension View {
    func pebrelCardSurface(_ palette: Palette, cornerRadius: CGFloat = 18) -> some View {
        self
            .background(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(Color(rgb: palette.background, opacity: palette.isDark ? 0.88 : 0.94))
            )
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(Color(rgb: palette.line, opacity: palette.isDark ? 0.55 : 0.85), lineWidth: 0.75)
            )
    }

    @ViewBuilder
    func pebrelGlassPill(_ palette: Palette, cornerRadius: CGFloat = 28) -> some View {
        if #available(iOS 26.0, *) {
            self.glassEffect(
                .regular,
                in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
            )
        } else {
            self
                .background(
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .fill(.ultraThinMaterial)
                        .overlay(
                            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                                .fill(Color(rgb: palette.background, opacity: palette.isDark ? 0.36 : 0.48))
                        )
                )
                .overlay(
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .strokeBorder(Color(rgb: palette.line, opacity: palette.isDark ? 0.6 : 0.9), lineWidth: 0.8)
                )
                .shadow(color: Color.black.opacity(palette.isDark ? 0.36 : 0.10), radius: 14, x: 0, y: 6)
        }
    }

    @ViewBuilder
    func pebrelProminentActionButton(_ palette: Palette) -> some View {
        if #available(iOS 26.0, *) {
            self
                .buttonStyle(.glassProminent)
                .tint(Color(rgb: palette.accent))
        } else {
            self
                .buttonStyle(.borderedProminent)
        }
    }

    @ViewBuilder
    func pebrelSecondaryActionButton() -> some View {
        if #available(iOS 26.0, *) {
            self.buttonStyle(.glass)
        } else {
            self.buttonStyle(.bordered)
        }
    }

    @ViewBuilder
    func pebrelBottomBarSurface() -> some View {
        if #available(iOS 26.0, *) {
            self
        } else {
            self.background(.ultraThinMaterial)
        }
    }
}
