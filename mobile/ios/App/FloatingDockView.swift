import SwiftUI
import PebrelCore

struct FloatingDockView: View {
    @Binding var selected: MainDestination
    let onNew: () -> Void
    @Environment(\.pebrelPalette) private var palette
    @Namespace private var selectionNamespace

    var body: some View {
        Group {
            if #available(iOS 26.0, *) {
                GlassEffectContainer(spacing: 12) {
                    HStack(spacing: 12) {
                        tabStrip
                            .padding(5)
                            .glassEffect(.regular.interactive(), in: Capsule())
                            .glassEffectID("dock.tabs", in: selectionNamespace)
                            .accessibilityElement(children: .contain)
                            .accessibilityIdentifier("main.dock")

                        Button(action: onNew) {
                            Image(systemName: "plus")
                                .font(.system(size: 22, weight: .semibold))
                                .foregroundStyle(Color(rgb: palette.accent))
                                .frame(width: 58, height: 58)
                                .contentShape(Circle())
                        }
                        .buttonStyle(.plain)
                        .glassEffect(.regular.interactive(), in: Circle())
                        .glassEffectID("dock.plus", in: selectionNamespace)
                        .accessibilityLabel(L10n.newConnection)
                        .accessibilityIdentifier("dock.new")
                    }
                }
            } else {
                HStack(spacing: 10) {
                    tabStrip
                        .padding(5)
                        .pebrelGlassPill(palette, cornerRadius: 27)
                        .accessibilityElement(children: .contain)
                        .accessibilityIdentifier("main.dock")

                    Button(action: onNew) {
                        Image(systemName: "plus")
                            .font(.system(size: 22, weight: .semibold))
                            .foregroundStyle(Color(rgb: palette.accent))
                            .frame(width: 58, height: 58)
                            .pebrelGlassPill(palette, cornerRadius: 29)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(L10n.newConnection)
                    .accessibilityIdentifier("dock.new")
                }
            }
        }
        .frame(maxWidth: 520)
        .padding(.horizontal, 18)
        .padding(.bottom, 10)
    }

    private var tabStrip: some View {
        HStack(spacing: 0) {
            ForEach(MainDestination.allCases) { item in
                let active = selected == item
                Button {
                    withAnimation(.snappy(duration: 0.24)) {
                        selected = item
                    }
                } label: {
                    VStack(spacing: 3) {
                        Image(systemName: item.systemImage)
                            .font(.system(size: 18, weight: active ? .semibold : .regular))
                        Text(item.label)
                            .font(.system(size: 11, weight: active ? .semibold : .medium))
                            .lineLimit(1)
                            .minimumScaleFactor(0.85)
                    }
                    .foregroundStyle(active ? Color(rgb: palette.accent) : Color(rgb: palette.muted))
                    .frame(maxWidth: .infinity)
                    .frame(minHeight: 48)
                    .background {
                        if active {
                            Capsule()
                                .fill(Color(rgb: palette.accent, opacity: palette.isDark ? 0.24 : 0.16))
                                .matchedGeometryEffect(id: "dock-pill", in: selectionNamespace)
                        }
                    }
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("dock.tab.\(item.rawValue)")
                .accessibilityAddTraits(active ? .isSelected : [])
            }
        }
    }
}
