import SwiftUI
import PebrelCore

struct SettingsView: View {
    @Bindable var model: AppModel
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        NavigationStack {
            ZStack {
                Color(rgb: palette.pageBackground).ignoresSafeArea()
                Form {
                    Section(L10n.t("外观", "Appearance")) {
                        Toggle(L10n.t("跟随系统明暗", "Follow system appearance"), isOn: Binding(
                            get: { model.settings.followSystem },
                            set: { model.updateTheme(name: model.settings.themeName, followSystem: $0) }
                        ))

                        NavigationLink {
                            ThemePickerView(model: model)
                        } label: {
                            HStack {
                                Text(L10n.t("主题", "Theme"))
                                Spacer()
                                Text(ThemeCatalog.displayName(for: model.resolvedTheme.name))
                                    .foregroundStyle(Color(rgb: palette.muted))
                            }
                        }
                    }
                    .listRowBackground(Color(rgb: palette.background))

                    Section(L10n.t("终端", "Terminal")) {
                        Picker(L10n.t("字体", "Font"), selection: Binding(
                            get: { model.settings.font },
                            set: { model.settings.font = $0; model.persist() }
                        )) {
                            ForEach(TerminalFontChoice.allCases, id: \.self) { font in
                                Text(font.displayName).tag(font)
                            }
                        }

                        Stepper(
                            value: Binding(
                                get: { model.settings.fontSize },
                                set: { model.updateFontSize($0) }
                            ),
                            in: AppSettings.minFontSize...AppSettings.maxFontSize
                        ) {
                            HStack {
                                Text(L10n.t("字号", "Font size"))
                                Spacer()
                                Text("\(model.settings.fontSize) pt")
                                    .font(.body.monospacedDigit())
                                    .foregroundStyle(Color(rgb: palette.muted))
                            }
                        }

                        Toggle(L10n.t("默认使用命令编辑器", "Use command composer by default"), isOn: Binding(
                            get: { model.settings.useCommandComposer },
                            set: { model.settings.useCommandComposer = $0; model.persist() }
                        ))
                    }
                    .listRowBackground(Color(rgb: palette.background))

                    Section {
                        VStack(alignment: .leading, spacing: 6) {
                            Label(L10n.t("后台连接说明", "Background connections"), systemImage: "clock.badge.exclamationmark")
                                .font(.subheadline.weight(.medium))
                                .foregroundStyle(Color(rgb: palette.foreground))
                            Text(L10n.t(
                                "iOS 系统会在应用切到后台约 30 秒后挂起网络。Pebrel 会在宽限期内整理状态，回到前台后自动重连；在 SSH 主机启用持久会话（tmux）可保留正在运行的命令。",
                                "iOS suspends background sockets after ~30 seconds. Pebrel uses the background grace window and reconnects on return; enable persistent tmux sessions on SSH hosts to keep commands running."
                            ))
                            .font(.caption)
                            .foregroundStyle(Color(rgb: palette.muted))
                        }
                        .padding(.vertical, 4)
                    } header: {
                        Text(L10n.t("后台与通知", "Background & Notifications"))
                    }
                    .listRowBackground(Color(rgb: palette.background))

                    Section(L10n.t("关于与许可", "About & Licenses")) {
                        HStack {
                            Text(L10n.t("版本", "Version"))
                            Spacer()
                            Text(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "dev")
                                .foregroundStyle(Color(rgb: palette.muted))
                        }
                        NavigationLink(L10n.t("开源许可", "Open-source licenses")) {
                            LicensesView()
                        }
                    }
                    .listRowBackground(Color(rgb: palette.background))
                }
                .scrollContentBackground(.hidden)
                .safeAreaPadding(.bottom, 92)
            }
            .navigationTitle(L10n.settings)
            .navigationBarTitleDisplayMode(.large)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("screen.settings")
        }
    }
}

struct ThemePickerView: View {
    @Bindable var model: AppModel
    @Environment(\.pebrelPalette) private var currentPalette

    var body: some View {
        List {
            ForEach(model.catalog.orderedNames, id: \.self) { name in
                if let sample = model.catalog.palettes[name] {
                    Button {
                        model.updateTheme(name: name, followSystem: false)
                    } label: {
                        HStack(spacing: 12) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("$ ssh atlas")
                                    .font(.system(size: 9, design: .monospaced))
                                    .foregroundStyle(Color(rgb: sample.accent))
                                Text("Cargo.toml")
                                    .font(.system(size: 9, design: .monospaced))
                                    .foregroundStyle(Color(rgb: sample.foreground))
                            }
                            .padding(8)
                            .frame(width: 84, height: 42, alignment: .leading)
                            .background(Color(rgb: sample.background), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .strokeBorder(Color(rgb: sample.line), lineWidth: 0.8)
                            )

                            Text(ThemeCatalog.displayName(for: name))
                                .foregroundStyle(Color(rgb: currentPalette.foreground))

                            Spacer()

                            if !model.settings.followSystem && model.settings.themeName == name {
                                Image(systemName: "checkmark")
                                    .foregroundStyle(Color(rgb: currentPalette.accent))
                            }
                        }
                    }
                    .listRowBackground(Color(rgb: currentPalette.background))
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(Color(rgb: currentPalette.pageBackground))
        .navigationTitle(L10n.t("选择主题", "Choose Theme"))
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct LicenseEntry: Identifiable {
    let title: String
    let text: String
    var id: String { title }
}

struct LicensesView: View {
    @Environment(\.pebrelPalette) private var palette
    @State private var entries: [LicenseEntry] = []

    var body: some View {
        List {
            if entries.isEmpty {
                Text(L10n.t("随包包含 Ghostty VT、JetBrains Mono、Maple Mono NF CN 及 Rust SSH 依赖许可。",
                            "Includes bundled licenses for Ghostty VT, JetBrains Mono, Maple Mono NF CN, and Rust SSH crates."))
                    .font(.footnote)
                    .foregroundStyle(Color(rgb: palette.muted))
            } else {
                ForEach(entries) { entry in
                    NavigationLink(entry.title) {
                        ScrollView {
                            Text(entry.text)
                                .font(.caption.monospaced())
                                .padding()
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .navigationTitle(entry.title)
                        .navigationBarTitleDisplayMode(.inline)
                    }
                }
            }
        }
        .navigationTitle(L10n.t("开源许可", "Licenses"))
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { loadLicenses() }
    }

    private func loadLicenses() {
        guard entries.isEmpty, let root = Bundle.main.resourceURL?.appendingPathComponent("Licenses") else { return }
        guard let enumerator = FileManager.default.enumerator(at: root, includingPropertiesForKeys: [.isRegularFileKey]) else { return }
        var loaded: [LicenseEntry] = []
        for case let url as URL in enumerator {
            guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true else { continue }
            if let text = try? String(contentsOf: url, encoding: .utf8) {
                let rel = url.path.replacingOccurrences(of: root.path + "/", with: "")
                loaded.append(LicenseEntry(title: rel, text: text))
            }
        }
        entries = loaded.sorted { $0.title < $1.title }
    }
}
