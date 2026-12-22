import SwiftUI
import PebrelCore

struct TerminalSessionView: View {
    @Bindable var model: AppModel
    @Bindable var session: LiveTerminalSession
    let onBack: () -> Void
    @Environment(\.pebrelPalette) private var palette

    @State private var modifiers = TerminalModifierState()
    @State private var useComposer: Bool = false
    @State private var draftCommand: String = ""
    @State private var zoomBannerSize: Int?
    @State private var gridVersion: Int = 0

    var body: some View {
        NavigationStack {
            ZStack(alignment: .top) {
                Color(rgb: palette.background).ignoresSafeArea()

                VStack(spacing: 0) {
                    if let banner = statusBanner {
                        HStack(spacing: 8) {
                            Image(systemName: session.state == .disconnected ? "exclamationmark.triangle.fill" : "arrow.triangle.2.circlepath")
                                .font(.caption)
                            Text(banner)
                                .font(.caption.weight(.medium))
                                .lineLimit(2)
                            Spacer()
                            if session.state == .disconnected && !session.isDemo {
                                Button(L10n.reconnect) {
                                    session.reconnect()
                                }
                                .font(.caption.weight(.semibold))
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .foregroundStyle(session.state == .disconnected ? Color(rgb: palette.red) : Color(rgb: palette.accent))
                        .background(Color(rgb: palette.selected, opacity: 0.92))
                    }

                    TerminalSurfaceRepresentable(
                        session: session,
                        fontName: model.settings.font.rawValue,
                        fontSize: CGFloat(model.settings.fontSize),
                        gridVersion: gridVersion,
                        activeModifiers: { modifiers.mask },
                        onConsumeModifiers: { modifiers.consumeOnce() },
                        onFontSizeChange: { next in
                            model.updateFontSize(next)
                            zoomBannerSize = next
                            DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) {
                                if zoomBannerSize == next { zoomBannerSize = nil }
                            }
                        }
                    )
                    .ignoresSafeArea(.container, edges: [.horizontal])

                    if useComposer {
                        commandComposerBar
                    }

                    accessoryKeyBar
                }

                if let zoomBannerSize {
                    Text("\(zoomBannerSize) pt")
                        .font(.caption.monospacedDigit().weight(.semibold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .pebrelGlassPill(palette, cornerRadius: 16)
                        .padding(.top, 14)
                        .transition(.opacity)
                }
            }
            .navigationTitle(session.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        onBack()
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "chevron.left")
                            Text(L10n.workspace)
                        }
                    }
                    .accessibilityIdentifier("terminal.back")
                }

                ToolbarItem(placement: .topBarTrailing) {
                    Menu {
                        Button {
                            useComposer.toggle()
                        } label: {
                            Label(
                                useComposer
                                    ? L10n.t("切换到直接输入", "Switch to direct input")
                                    : L10n.t("打开命令编辑器", "Open command composer"),
                                systemImage: useComposer ? "keyboard" : "text.cursor"
                            )
                        }
                        Button {
                            model.updateFontSize(model.settings.fontSize + 1)
                        } label: {
                            Label(L10n.t("增大字号", "Increase font size"), systemImage: "textformat.size.larger")
                        }
                        Button {
                            model.updateFontSize(model.settings.fontSize - 1)
                        } label: {
                            Label(L10n.t("减小字号", "Decrease font size"), systemImage: "textformat.size.smaller")
                        }
                        Button {
                            UIPasteboard.general.string = session.grid.visiblePlainText()
                        } label: {
                            Label(L10n.t("复制当前屏幕", "Copy screen text"), systemImage: "doc.on.doc")
                        }
                        Button {
                            if let paste = UIPasteboard.general.string, !paste.isEmpty {
                                session.send(session.grid.encodePaste(paste))
                            }
                        } label: {
                            Label(L10n.t("粘贴", "Paste"), systemImage: "doc.on.clipboard")
                        }
                        if !session.isDemo {
                            Divider()
                            Button {
                                session.reconnect()
                            } label: {
                                Label(L10n.reconnect, systemImage: "arrow.clockwise")
                            }
                        }
                        Divider()
                        Button(role: .destructive) {
                            model.closeSession(session)
                        } label: {
                            Label(L10n.closeSession, systemImage: "xmark.circle")
                        }
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                }
            }
            .onAppear {
                useComposer = model.settings.useCommandComposer
                session.onGridUpdated = { gridVersion &+= 1 }
            }
            .sheet(item: $session.pendingHostKey) { prompt in
                HostKeyVerificationSheet(prompt: prompt) { accept in
                    session.answerHostKey(accept: accept)
                }
                .environment(\.pebrelPalette, palette)
                .tint(Color(rgb: palette.accent))
            }
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("screen.terminal")
        }
    }

    private var statusBanner: String? {
        switch session.state {
        case .connected: return nil
        case .connecting: return session.statusMessage ?? L10n.connecting
        case .awaitingHostKey: return L10n.t("等待核对主机指纹…", "Waiting for host key verification…")
        case .reconnecting: return L10n.reconnecting
        case .disconnected: return session.statusMessage ?? session.lastError ?? L10n.disconnected
        }
    }

    private var commandComposerBar: some View {
        HStack(spacing: 8) {
            TextField(L10n.t("输入命令后发送…", "Compose command…"), text: $draftCommand, axis: .vertical)
                .lineLimit(1...4)
                .font(.custom(model.settings.font.rawValue, size: 14))
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(Color(rgb: palette.pageBackground), in: RoundedRectangle(cornerRadius: 12, style: .continuous))

            Button {
                guard session.isDemo || session.state == .connected else { return }
                let payload = draftCommand + "\r"
                session.send(Data(payload.utf8))
                draftCommand = ""
            } label: {
                Image(systemName: "arrow.up.circle.fill")
                    .font(.title2)
                    .foregroundStyle(Color(rgb: palette.accent))
            }
            .disabled(draftCommand.isEmpty || (!session.isDemo && session.state != .connected))
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .pebrelGlassPill(palette, cornerRadius: 18)
        .padding(.horizontal, 10)
        .padding(.vertical, 4)
    }

    private var accessoryKeyBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                modifierChip(label: "Ctrl", latch: modifiers.ctrl) {
                    modifiers.ctrl.tap()
                } onDoubleTap: {
                    modifiers.ctrl.doubleTap()
                }

                modifierChip(label: "Alt", latch: modifiers.alt) {
                    modifiers.alt.tap()
                } onDoubleTap: {
                    modifiers.alt.doubleTap()
                }

                ForEach(ShortcutKey.defaultAccessoryKeys + model.settings.customShortcuts) { key in
                    Button {
                        sendShortcut(key)
                    } label: {
                        Text(key.label)
                            .font(.system(size: 13, weight: .medium, design: .monospaced))
                            .foregroundStyle(Color(rgb: palette.foreground))
                            .padding(.horizontal, 11)
                            .frame(minWidth: 38, minHeight: 34)
                            .background(Color(rgb: palette.background), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 9, style: .continuous)
                                    .strokeBorder(Color(rgb: palette.line), lineWidth: 0.7)
                            )
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
        }
        .background(Color(rgb: palette.pageBackground))
        .overlay(alignment: .top) {
            Divider().overlay(Color(rgb: palette.line))
        }
    }

    private func modifierChip(
        label: String,
        latch: ModifierLatch,
        onTap: @escaping () -> Void,
        onDoubleTap: @escaping () -> Void
    ) -> some View {
        Text(latch == .locked ? "\(label)•" : label)
            .font(.system(size: 13, weight: .semibold, design: .monospaced))
            .foregroundStyle(latch.isActive ? Color(rgb: palette.background) : Color(rgb: palette.foreground))
            .padding(.horizontal, 11)
            .frame(minWidth: 44, minHeight: 34)
            .background(
                latch.isActive ? Color(rgb: palette.accent) : Color(rgb: palette.background),
                in: RoundedRectangle(cornerRadius: 9, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .strokeBorder(Color(rgb: palette.line), lineWidth: 0.7)
            )
            .onTapGesture(count: 2, perform: onDoubleTap)
            .onTapGesture(count: 1, perform: onTap)
    }

    private func sendShortcut(_ key: ShortcutKey) {
        if key.hid != 0 {
            let combinedMods = key.modifiers | modifiers.mask
            let encoded = session.grid.encodeKey(hid: key.hid, mods: combinedMods, text: key.text)
            modifiers.consumeOnce()
            if !encoded.isEmpty {
                session.send(encoded)
                return
            }
        }
        if !key.text.isEmpty {
            modifiers.consumeOnce()
            session.send(Data(key.text.utf8))
        }
    }
}

private struct TerminalSurfaceRepresentable: UIViewRepresentable {
    let session: LiveTerminalSession
    let fontName: String
    let fontSize: CGFloat
    let gridVersion: Int
    let activeModifiers: () -> UInt16
    let onConsumeModifiers: () -> Void
    let onFontSizeChange: (Int) -> Void

    func makeUIView(context: Context) -> TerminalCanvas {
        let view = TerminalCanvas(grid: session.grid, fontName: fontName, fontSize: fontSize)
        view.onSendData = { data in session.send(data) }
        view.onResizeGrid = { cols, rows, cw, ch in session.resize(columns: cols, rows: rows, cellW: cw, cellH: ch) }
        view.onFontSizeChange = onFontSizeChange
        view.activeModifiers = activeModifiers
        view.onConsumeModifiers = onConsumeModifiers
        return view
    }

    func updateUIView(_ uiView: TerminalCanvas, context: Context) {
        uiView.activeModifiers = activeModifiers
        uiView.onConsumeModifiers = onConsumeModifiers
        uiView.updateFont(name: fontName, size: fontSize)
        _ = gridVersion
        uiView.refresh()
    }
}
