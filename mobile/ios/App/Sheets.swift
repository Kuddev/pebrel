import Network
import SwiftUI
import UniformTypeIdentifiers
import PebrelCore

struct NewConnectionSheet: View {
    let onComputer: () -> Void
    let onSshHost: () -> Void
    let onDeployRelay: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        NavigationStack {
            List {
                // Intentionally omits local shell: iOS forbids local fork/exec shells.
                Section {
                    actionRow(
                        icon: "desktopcomputer",
                        title: L10n.connectComputer,
                        subtitle: L10n.connectComputerHint,
                        identifier: "new.connect.computer"
                    ) {
                        onComputer()
                        dismiss()
                    }
                    actionRow(
                        icon: "terminal",
                        title: L10n.addSshHost,
                        subtitle: L10n.addSshHostHint,
                        identifier: "new.connect.ssh"
                    ) {
                        onSshHost()
                        dismiss()
                    }
                    actionRow(
                        icon: "slider.horizontal.3",
                        title: L10n.deployRelay,
                        subtitle: L10n.deployRelayHint,
                        identifier: "new.connect.relay"
                    ) {
                        onDeployRelay()
                        dismiss()
                    }
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(Color(rgb: palette.pageBackground))
            .navigationTitle(L10n.newConnection)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.cancel) { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .accessibilityIdentifier("sheet.new.connection")
    }

    private func actionRow(icon: String, title: String, subtitle: String, identifier: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Image(systemName: icon)
                    .font(.system(size: 18, weight: .medium))
                    .foregroundStyle(Color(rgb: palette.accent))
                    .frame(width: 36, height: 36)
                    .background(Color(rgb: palette.selected), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.body.weight(.medium))
                        .foregroundStyle(Color(rgb: palette.foreground))
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(Color(rgb: palette.muted))
                }
            }
            .padding(.vertical, 4)
        }
        .listRowBackground(Color(rgb: palette.background))
        .accessibilityIdentifier(identifier)
    }
}

struct HostFormSheet: View {
    let existing: HostProfile?
    let catalog: HostIconCatalog
    let onSave: (HostProfile, Data?, Bool) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pebrelPalette) private var palette

    @State private var name: String
    @State private var icon: String
    @State private var host: String
    @State private var portText: String
    @State private var username: String
    @State private var authMethod: AuthMethod
    @State private var password: String = ""
    @State private var privateKeyData: Data = Data()
    @State private var privateKeyFileName: String = ""
    @State private var saveCredential: Bool
    @State private var sessionMode: SshSessionMode
    @State private var showingIconPicker = false
    @State private var showingKeyImporter = false
    @State private var errorMessage: String?

    init(
        existing: HostProfile? = nil,
        catalog: HostIconCatalog = .fallback,
        onSave: @escaping (HostProfile, Data?, Bool) -> Void
    ) {
        self.existing = existing
        self.catalog = catalog
        self.onSave = onSave
        _name = State(initialValue: existing?.name ?? "")
        _icon = State(initialValue: existing?.icon ?? HostIconCatalog.defaultID)
        _host = State(initialValue: existing?.host ?? "")
        _portText = State(initialValue: existing.map { String($0.port) } ?? "22")
        _username = State(initialValue: existing?.username ?? "")
        _authMethod = State(initialValue: existing?.authMethod ?? .password)
        _saveCredential = State(initialValue: existing?.saveCredential ?? true)
        _sessionMode = State(initialValue: existing?.sessionMode ?? .persistentTmux)
    }

    var body: some View {
        let selectedIconLabel = catalog.resolve(icon).label(chinese: L10n.isChinese)
        NavigationStack {
            Form {
                Section {
                    HStack(spacing: 12) {
                        HostIconTrigger(iconID: icon, catalog: catalog) {
                            showingIconPicker = true
                        }
                        TextField(L10n.t("名称（可选）", "Name (optional)"), text: $name)
                            .autocorrectionDisabled()
                    }
                    TextField(L10n.t("地址，例如 10.0.0.1", "Host address, e.g. 10.0.0.1"), text: $host)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                    TextField(L10n.t("端口", "Port"), text: $portText)
                        .keyboardType(.numberPad)
                    TextField(L10n.t("用户名", "Username"), text: $username)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                } header: {
                    HStack {
                        Text(L10n.t("主机", "Host"))
                        Spacer()
                        Button {
                            showingIconPicker = true
                        } label: {
                            HStack(spacing: 4) {
                                Text(L10n.t("图标：\(selectedIconLabel)", "Icon: \(selectedIconLabel)"))
                                Image(systemName: "chevron.down")
                                    .font(.caption2.weight(.semibold))
                            }
                            .font(.caption.weight(.medium))
                            .foregroundStyle(Color(rgb: palette.accent))
                            .textCase(nil)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("host.icon.header.button")
                    }
                }

                Section(L10n.t("认证", "Authentication")) {
                    Picker(L10n.t("方式", "Method"), selection: $authMethod) {
                        Text(L10n.t("密码", "Password")).tag(AuthMethod.password)
                        Text(L10n.t("私钥文件", "Private key")).tag(AuthMethod.privateKey)
                    }
                    .pickerStyle(.segmented)

                    if authMethod == .password {
                        SecureField(
                            existing == nil
                                ? L10n.t("输入密码", "Enter password")
                                : L10n.t("留空则保留已保存密码", "Leave blank to keep saved password"),
                            text: $password
                        )
                    } else {
                        Button {
                            showingKeyImporter = true
                        } label: {
                            HStack {
                                Label(
                                    privateKeyFileName.isEmpty
                                        ? L10n.t("从文件导入私钥", "Import private key file")
                                        : privateKeyFileName,
                                    systemImage: "key"
                                )
                                Spacer()
                                if !privateKeyData.isEmpty {
                                    Text("\(privateKeyData.count) B")
                                        .font(.caption.monospacedDigit())
                                        .foregroundStyle(Color(rgb: palette.muted))
                                }
                            }
                        }
                    }

                    Toggle(L10n.t("保存到系统钥匙串", "Save credential in Keychain"), isOn: $saveCredential)
                }

                Section {
                    Picker(L10n.t("会话模式", "Session mode"), selection: $sessionMode) {
                        Text(L10n.t("持久会话（自动附着 tmux）", "Persistent (auto-attach tmux)")).tag(SshSessionMode.persistentTmux)
                        Text(L10n.t("普通终端", "Standard shell")).tag(SshSessionMode.standard)
                    }
                } header: {
                    Text(L10n.t("会话", "Session"))
                } footer: {
                    Text(L10n.t(
                        "iOS 进入后台约 30 秒后系统会挂起网络连接。若主机安装了 tmux，持久会话可在回到前台重连后恢复现场。",
                        "iOS suspends network sockets ~30 seconds after backgrounding. Persistent mode attaches to tmux when available so your work survives reconnect."
                    ))
                }

                if let errorMessage {
                    Section {
                        Text(errorMessage)
                            .foregroundStyle(Color(rgb: palette.red))
                            .font(.footnote)
                    }
                }
            }
            .navigationTitle(existing == nil ? L10n.addSshHost : L10n.t("编辑 SSH 主机", "Edit SSH host"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.save) { submit(connectNow: false) }
                }
            }
            .safeAreaInset(edge: .bottom) {
                Button {
                    submit(connectNow: true)
                } label: {
                    Text(L10n.t("保存并连接", "Save & Connect"))
                        .font(.headline)
                        .foregroundStyle(palette.isDark ? Color(rgb: palette.background) : Color.white)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 12)
                }
                .pebrelProminentActionButton(palette)
                .padding(.horizontal, 20)
                .padding(.vertical, 10)
                .pebrelBottomBarSurface()
            }
            .sheet(isPresented: $showingIconPicker) {
                HostIconPickerSheet(selectedID: icon, catalog: catalog) { picked in
                    icon = picked
                }
                .environment(\.pebrelPalette, palette)
                .tint(Color(rgb: palette.accent))
            }
            .fileImporter(isPresented: $showingKeyImporter, allowedContentTypes: [.data, .plainText]) { result in
                if case .success(let url) = result {
                    let accessed = url.startAccessingSecurityScopedResource()
                    defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                    if let data = try? Data(contentsOf: url), data.count <= 65536 {
                        privateKeyData = data
                        privateKeyFileName = url.lastPathComponent
                    } else {
                        errorMessage = L10n.t("无法读取私钥或文件超过 64 KiB", "Could not read key file or file exceeds 64 KiB.")
                    }
                }
            }
        }
        .accessibilityIdentifier("sheet.host.form")
    }

    private func submit(connectNow: Bool) {
        switch InputValidation.validateHost(host: host, portText: portText, username: username) {
        case .failure(.emptyHost):
            errorMessage = L10n.t("请输入有效的主机地址", "Enter a valid host address.")
            return
        case .failure(.invalidPort):
            errorMessage = L10n.t("端口需为 1–65535 之间的整数", "Port must be between 1 and 65535.")
            return
        case .failure(.emptyUsername):
            errorMessage = L10n.t("请输入用户名", "Enter a username.")
            return
        case .success(let port):
            let trimmedHost = host.trimmingCharacters(in: .whitespacesAndNewlines)
            let endpointChanged = existing.map { $0.host != trimmedHost || $0.port != port } ?? false
            let profile = HostProfile(
                id: existing?.id ?? UUID(),
                name: name.trimmingCharacters(in: .whitespacesAndNewlines),
                host: trimmedHost,
                port: port,
                username: username.trimmingCharacters(in: .whitespacesAndNewlines),
                icon: icon,
                authMethod: authMethod,
                fingerprint: endpointChanged ? nil : existing?.fingerprint,
                sessionMode: sessionMode,
                saveCredential: saveCredential,
                lastConnectedAt: existing?.lastConnectedAt
            )
            let secret: Data? = authMethod == .password
                ? (password.isEmpty ? nil : Data(password.utf8))
                : (privateKeyData.isEmpty ? nil : privateKeyData)
            onSave(profile, secret, connectNow)
            dismiss()
        }
    }
}

struct HostKeyVerificationSheet: View {
    let prompt: HostKeyPrompt
    let onDecision: (Bool) -> Void
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 18) {
                Label(L10n.t("核对主机指纹", "Verify host fingerprint"), systemImage: "checkmark.shield")
                    .font(.title3.weight(.semibold))
                    .foregroundStyle(Color(rgb: palette.foreground))

                Text(L10n.t(
                    "首次连接 \(prompt.hostTitle)（\(prompt.endpoint)）前，请确认服务器公钥指纹：",
                    "Before connecting to \(prompt.hostTitle) (\(prompt.endpoint)), verify the server key fingerprint:"
                ))
                .font(.subheadline)
                .foregroundStyle(Color(rgb: palette.muted))

                Text(prompt.fingerprint)
                    .font(.footnote.monospaced())
                    .textSelection(.enabled)
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .pebrelCardSurface(palette, cornerRadius: 12)

                Spacer()

                Button {
                    onDecision(true)
                } label: {
                    Text(L10n.t("信任并连接", "Trust & Connect"))
                        .font(.headline)
                        .foregroundStyle(palette.isDark ? Color(rgb: palette.background) : Color.white)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 12)
                }
                .pebrelProminentActionButton(palette)
            }
            .padding(22)
            .background(Color(rgb: palette.pageBackground))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.cancel) { onDecision(false) }
                }
            }
        }
        .presentationDetents([.medium])
        .interactiveDismissDisabled()
    }
}

struct ConnectComputerSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pebrelPalette) private var palette
    @State private var code = ""
    @State private var discovered: [String] = []
    @State private var browser: NWBrowser?
    @State private var statusNote: String?

    var body: some View {
        NavigationStack {
            Form {
                Section(L10n.t("8 位配对码", "8-digit pairing code")) {
                    TextField("1234-5678", text: $code)
                        .font(.title2.monospacedDigit())
                        .keyboardType(.numberPad)
                        .onChange(of: code) { _, newValue in
                            let formatted = InputValidation.formatPairingCode(newValue)
                            if formatted != newValue { code = formatted }
                        }

                    Button {
                        let digits = InputValidation.pairingDigits(code)
                        if digits.count == 8 {
                            statusNote = L10n.t(
                                "正在局域网与中转中查找配对码 \(InputValidation.formatPairingCode(digits))…",
                                "Looking up pairing code \(InputValidation.formatPairingCode(digits)) on LAN & relay…"
                            )
                        }
                    } label: {
                        Text(L10n.t("开始配对", "Pair computer"))
                            .frame(maxWidth: .infinity)
                    }
                    .disabled(InputValidation.pairingDigits(code).count != 8)
                }

                Section {
                    if discovered.isEmpty {
                        HStack(spacing: 10) {
                            ProgressView()
                            Text(L10n.t("正在扫描局域网内的 Pebrel 桌面端…", "Scanning LAN for Pebrel desktop…"))
                                .font(.footnote)
                                .foregroundStyle(Color(rgb: palette.muted))
                        }
                    } else {
                        ForEach(discovered, id: \.self) { name in
                            Label(name, systemImage: "desktopcomputer")
                        }
                    }
                } header: {
                    Text(L10n.t("局域网发现（Bonjour）", "Local network (Bonjour)"))
                } footer: {
                    Text(L10n.t(
                        "通过系统 NWBrowser 发现 _pebrel-pair._tcp 服务；在桌面端「连接手机」页打开配对码即可自动发现。",
                        "Discovers _pebrel-pair._tcp via system NWBrowser. Open Connect Mobile on your desktop to appear here."
                    ))
                }

                if let statusNote {
                    Section {
                        Text(statusNote)
                            .font(.footnote)
                            .foregroundStyle(Color(rgb: palette.accent))
                    }
                }
            }
            .navigationTitle(L10n.connectComputer)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.cancel) { dismiss() }
                }
            }
            .onAppear { startDiscovery() }
            .onDisappear { browser?.cancel(); browser = nil }
        }
        .presentationDetents([.medium, .large])
    }

    private func startDiscovery() {
        let descriptor = NWBrowser.Descriptor.bonjour(type: "_pebrel-pair._tcp", domain: nil)
        let nw = NWBrowser(for: descriptor, using: .tcp)
        nw.browseResultsChangedHandler = { results, _ in
            let names = results.compactMap { result -> String? in
                if case .service(let name, _, _, _) = result.endpoint { return name }
                return nil
            }.sorted()
            DispatchQueue.main.async { self.discovered = names }
        }
        nw.start(queue: .global(qos: .utility))
        browser = nw
    }
}

struct DeployRelaySheet: View {
    let hosts: [HostProfile]
    let onSelectHost: (HostProfile) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Text(L10n.t(
                        "选择一台具有公网 IP 的 SSH 主机，在终端中部署端到端加密中转服务（Noise 协议），中转服务器无法解密终端内容。",
                        "Pick a reachable SSH host to deploy an end-to-end encrypted Noise relay. The relay never sees plaintext terminal traffic."
                    ))
                    .font(.footnote)
                    .foregroundStyle(Color(rgb: palette.muted))
                }

                Section(L10n.sshHosts) {
                    if hosts.isEmpty {
                        Text(L10n.noHosts)
                            .font(.footnote)
                            .foregroundStyle(Color(rgb: palette.muted))
                    } else {
                        ForEach(hosts) { host in
                            Button {
                                dismiss()
                                onSelectHost(host)
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(host.displayTitle).foregroundStyle(Color(rgb: palette.foreground))
                                    Text(host.endpointLabel).font(.caption.monospaced()).foregroundStyle(Color(rgb: palette.muted))
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle(L10n.deployRelay)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.cancel) { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
