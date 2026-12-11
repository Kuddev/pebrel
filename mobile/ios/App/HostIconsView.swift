import SwiftUI
import PebrelCore

struct HostSymbolView: View {
    let iconID: String
    let catalog: HostIconCatalog
    var size: CGFloat = 20
    var tint: Color

    var body: some View {
        let spec = catalog.resolve(iconID)
        let clampedInk = max(0.75, min(1.25, spec.inkEm))
        let fontSize = size * (0.94 / clampedInk)
        Text(spec.glyph)
            .font(.custom(TerminalFontChoice.mapleMono.rawValue, size: fontSize))
            .foregroundStyle(tint)
            .frame(width: size, height: size, alignment: .center)
            .minimumScaleFactor(0.6)
            .lineLimit(1)
            .accessibilityHidden(true)
    }
}

struct HostIconTrigger: View {
    let iconID: String
    let catalog: HostIconCatalog
    let action: () -> Void
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        let spec = catalog.resolve(iconID)
        Button(action: action) {
            ZStack {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(Color(rgb: palette.selected, opacity: palette.isDark ? 0.72 : 0.85))
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(Color(rgb: palette.line), lineWidth: 0.8)
                HostSymbolView(iconID: spec.id, catalog: catalog, size: 22, tint: Color(rgb: palette.accent))
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
                    .foregroundStyle(Color(rgb: palette.muted))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
                    .padding(4)
            }
            .frame(width: 44, height: 44)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(L10n.t("主机图标", "Host icon"))
        .accessibilityValue(spec.label(chinese: L10n.isChinese))
        .accessibilityIdentifier("host.icon.trigger")
    }
}

struct HostIconPickerSheet: View {
    let selectedID: String
    let catalog: HostIconCatalog
    let onSelect: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pebrelPalette) private var palette

    private let columns = Array(repeating: GridItem(.flexible(), spacing: 10), count: 4)

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    if !catalog.linuxIcons.isEmpty {
                        iconGroup(
                            title: L10n.t("Linux 发行版", "Linux distributions"),
                            icons: catalog.linuxIcons
                        )
                    }
                    if !catalog.platformIcons.isEmpty {
                        iconGroup(
                            title: L10n.t("平台与角色", "Platforms & roles"),
                            icons: catalog.platformIcons
                        )
                    }
                }
                .padding(.horizontal, 20)
                .padding(.top, 12)
                .padding(.bottom, 28)
            }
            .background(Color(rgb: palette.pageBackground).ignoresSafeArea())
            .navigationTitle(L10n.t("选择主机图标", "Choose host icon"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Text(L10n.t("\(catalog.icons.count) 个", "\(catalog.icons.count)"))
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(Color(rgb: palette.muted))
                }
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.cancel) { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .accessibilityIdentifier("sheet.host.icons")
    }

    private func iconGroup(title: String, icons: [HostIconSpec]) -> some View {
        let resolvedSelected = catalog.resolve(selectedID).id
        return VStack(alignment: .leading, spacing: 10) {
            Text(title)
                .font(.footnote.weight(.medium))
                .foregroundStyle(Color(rgb: palette.muted))
                .padding(.leading, 2)

            LazyVGrid(columns: columns, spacing: 10) {
                ForEach(icons) { entry in
                    let active = entry.id == resolvedSelected
                    Button {
                        onSelect(entry.id)
                        dismiss()
                    } label: {
                        VStack(spacing: 7) {
                            HostSymbolView(
                                iconID: entry.id,
                                catalog: catalog,
                                size: 22,
                                tint: active ? Color(rgb: palette.accent) : Color(rgb: palette.muted)
                            )
                            Text(entry.label(chinese: L10n.isChinese))
                                .font(.caption2.weight(active ? .semibold : .regular))
                                .foregroundStyle(active ? Color(rgb: palette.accent) : Color(rgb: palette.foreground))
                                .lineLimit(1)
                                .minimumScaleFactor(0.8)
                        }
                        .frame(maxWidth: .infinity)
                        .frame(minHeight: 64)
                        .padding(.horizontal, 4)
                        .padding(.vertical, 8)
                        .background(
                            RoundedRectangle(cornerRadius: 13, style: .continuous)
                                .fill(
                                    active
                                        ? Color(rgb: palette.accent, opacity: palette.isDark ? 0.18 : 0.12)
                                        : Color(rgb: palette.background, opacity: palette.isDark ? 0.82 : 0.94)
                                )
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 13, style: .continuous)
                                .strokeBorder(
                                    active ? Color(rgb: palette.accent) : Color(rgb: palette.line, opacity: 0.7),
                                    lineWidth: active ? 1.5 : 0.75
                                )
                        )
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("host.icon.\(entry.id)")
                    .accessibilityAddTraits(active ? .isSelected : [])
                }
            }
        }
    }
}
