import Foundation
import Observation
import SwiftUI
import PebrelCore

enum MainDestination: String, CaseIterable, Identifiable {
    case workspace
    case devices
    case settings

    var id: String { rawValue }

    var label: String {
        switch self {
        case .workspace: return L10n.workspace
        case .devices: return L10n.devices
        case .settings: return L10n.settings
        }
    }

    var systemImage: String {
        switch self {
        case .workspace: return "terminal"
        case .devices: return "desktopcomputer"
        case .settings: return "gearshape"
        }
    }
}

enum ActiveSheet: Identifiable {
    case newConnection
    case addHost
    case editHost(HostProfile)
    case connectComputer
    case deployRelay

    var id: String {
        switch self {
        case .newConnection: return "new-connection"
        case .addHost: return "add-host"
        case .editHost(let host): return "edit-\(host.id.uuidString)"
        case .connectComputer: return "connect-computer"
        case .deployRelay: return "deploy-relay"
        }
    }
}

@MainActor
@Observable
final class AppModel {
    let catalog: ThemeCatalog
    let hostIcons: HostIconCatalog
    let store: WorkspaceStore
    let keychain: KeychainStore

    var destination: MainDestination = .workspace
    var hosts: [HostProfile] = []
    var computers: [PairedComputer] = []
    var settings: AppSettings = AppSettings()
    var connectionOnboardingCompleted: Bool = false
    var sessions: [LiveTerminalSession] = []
    var activeSessionID: String?
    var activeSheet: ActiveSheet?
    var pendingSheet: ActiveSheet?
    var systemIsDark: Bool = false

    private let bundledDemoTranscript: [String]
    private var demoHostIDs: Set<UUID> = []
    private var demoComputerIDs: Set<String> = []

    init(
        store: WorkspaceStore = WorkspaceStore(directory: WorkspaceStore.defaultDirectory()),
        keychain: KeychainStore = KeychainStore()
    ) {
        self.store = store
        self.keychain = keychain
        if let url = Bundle.main.url(forResource: "host-icons", withExtension: "json"),
           let data = try? Data(contentsOf: url),
           let loadedIcons = try? HostIconCatalog.load(data) {
            self.hostIcons = loadedIcons
        } else {
            self.hostIcons = HostIconCatalog.fallback
        }
        if let url = Bundle.main.url(forResource: "themes", withExtension: "json"),
           let data = try? Data(contentsOf: url),
           let palettes = try? Palette.load(data) {
            self.catalog = ThemeCatalog(palettes: palettes)
        } else {
            self.catalog = ThemeCatalog(palettes: [
                ThemeCatalog.defaultLight: Palette(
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
            ])
        }
        if let url = Bundle.main.url(forResource: "Session", withExtension: "json"),
           let data = try? Data(contentsOf: url),
           let lines = try? JSONDecoder().decode([String].self, from: data) {
            self.bundledDemoTranscript = lines
        } else {
            self.bundledDemoTranscript = ["dev@atlas ~/pebrel $ ls\r\nCargo.toml  mobile  pebrel_app\r\n"]
        }

        let persisted = store.load()
        self.hosts = persisted.hosts
        self.computers = persisted.computers
        self.settings = persisted.settings
        self.connectionOnboardingCompleted = persisted.connectionOnboardingCompleted
            || !persisted.hosts.isEmpty
            || !persisted.computers.isEmpty

        applyLaunchArguments()
    }

    var shouldShowOnboarding: Bool {
        !connectionOnboardingCompleted && hosts.isEmpty && computers.isEmpty && sessions.isEmpty
    }

    func completeOnboarding() {
        guard !connectionOnboardingCompleted else { return }
        connectionOnboardingCompleted = true
        persist()
    }

    var resolvedTheme: (name: String, palette: Palette) {
        catalog.resolve(
            themeName: settings.themeName,
            followSystem: settings.followSystem,
            systemIsDark: systemIsDark
        )
    }

    var palette: Palette { resolvedTheme.palette }

    var activeSession: LiveTerminalSession? {
        guard let activeSessionID else { return nil }
        return sessions.first { $0.id == activeSessionID }
    }

    var isWorkspaceEmpty: Bool {
        sessions.isEmpty && hosts.isEmpty && computers.isEmpty
    }

    private func applyLaunchArguments() {
        let args = ProcessInfo.processInfo.arguments
        if let themeArg = args.first(where: { $0.hasPrefix("-theme=") }) {
            let name = String(themeArg.dropFirst("-theme=".count))
            if catalog.palettes[name] != nil {
                settings.followSystem = false
                settings.themeName = name
            }
        }
        let screenArg = args.first(where: { $0.hasPrefix("-screen=") }).map { String($0.dropFirst("-screen=".count)) }
        let isCapture = args.contains("-capture")
        let isDemo = (args.contains("-demo") || isCapture) && screenArg != "onboarding"
        if isDemo {
            loadDemoData()
            connectionOnboardingCompleted = true
        }
        if let screenArg {
            switch screenArg {
            case "onboarding":
                hosts = []
                computers = []
                sessions = []
                activeSessionID = nil
                activeSheet = nil
                connectionOnboardingCompleted = false
            case "workspace":
                destination = .workspace
                activeSessionID = nil
                connectionOnboardingCompleted = true
            case "devices":
                destination = .devices
                activeSessionID = nil
                connectionOnboardingCompleted = true
            case "settings":
                destination = .settings
                activeSessionID = nil
                connectionOnboardingCompleted = true
            case "new-connection":
                destination = .workspace
                activeSessionID = nil
                connectionOnboardingCompleted = true
                activeSheet = .newConnection
            case "terminal":
                connectionOnboardingCompleted = true
                activeSessionID = sessions.first?.id
            default:
                break
            }
        } else if isCapture {
            connectionOnboardingCompleted = true
            activeSessionID = sessions.first?.id
        }
    }

    func loadDemoData() {
        let demo = DemoWorkspace.sampleWorkspace()
        // Track only fixtures inserted for this launch, never infer provenance from saved IDs.
        if hosts.isEmpty {
            hosts = demo.hosts
            demoHostIDs = Set(demo.hosts.map(\.id))
        }
        if computers.isEmpty {
            computers = demo.computers
            demoComputerIDs = Set(demo.computers.map(\.id))
        }
        loadDemoSessions()
    }

    private func loadDemoSessions() {
        if sessions.isEmpty {
            let fixtures = DemoWorkspace.sampleSessions(defaultTranscript: bundledDemoTranscript)
            sessions = fixtures.map { fixture in
                let session = LiveTerminalSession(
                    id: fixture.id,
                    title: fixture.title,
                    subtitle: fixture.subtitle,
                    cwd: fixture.cwd,
                    state: fixture.state,
                    isDemo: true,
                    previewLines: fixture.previewLines,
                    palette: palette,
                    history: UInt16(AppSettings.clampScrollbackLines(settings.scrollbackLines))
                )
                session.feedTranscript(fixture.transcript)
                return session
            }
        }
    }

    func openDemoSession() {
        connectionOnboardingCompleted = true
        loadDemoSessions()
        activeSessionID = sessions.first?.id
        persist()
    }

    func persist() {
        let snapshot = PersistedWorkspace(
            hosts: hosts.filter { !demoHostIDs.contains($0.id) },
            computers: computers.filter { !demoComputerIDs.contains($0.id) },
            settings: settings,
            connectionOnboardingCompleted: connectionOnboardingCompleted
        )
        try? store.save(snapshot)
    }

    func updateSystemAppearance(isDark: Bool) {
        guard systemIsDark != isDark else { return }
        systemIsDark = isDark
        if settings.followSystem {
            let currentPalette = palette
            for session in sessions {
                session.applyPalette(currentPalette)
            }
        }
    }

    func updateTheme(name: String, followSystem: Bool) {
        settings.themeName = name
        settings.followSystem = followSystem
        let currentPalette = palette
        for session in sessions {
            session.applyPalette(currentPalette)
        }
        persist()
    }

    func updateFontSize(_ size: Int) {
        settings.fontSize = AppSettings.clampFontSize(size)
        persist()
    }

    func upsertHost(_ host: HostProfile, secret: Data?) {
        let previousAuth: AuthMethod?
        if let idx = hosts.firstIndex(where: { $0.id == host.id }) {
            previousAuth = hosts[idx].authMethod
            hosts[idx] = host
        } else {
            previousAuth = nil
            hosts.insert(host, at: 0)
        }
        if host.saveCredential, let secret, !secret.isEmpty {
            keychain.saveSecret(secret, forKey: host.id.uuidString)
        } else if !host.saveCredential || (previousAuth != nil && previousAuth != host.authMethod) {
            keychain.deleteSecret(forKey: host.id.uuidString)
        }
        connectionOnboardingCompleted = true
        persist()
    }

    func deleteHost(_ host: HostProfile) {
        hosts.removeAll { $0.id == host.id }
        keychain.deleteSecret(forKey: host.id.uuidString)
        connectionOnboardingCompleted = true
        persist()
    }

    func connectHost(_ host: HostProfile, overrideSecret: Data? = nil) {
        let secret = overrideSecret ?? keychain.loadSecret(forKey: host.id.uuidString) ?? Data()
        let session = LiveTerminalSession(
            hostProfile: host,
            title: host.displayTitle,
            subtitle: host.endpointLabel,
            cwd: "~",
            state: .connecting,
            isDemo: false,
            palette: palette,
            history: UInt16(AppSettings.clampScrollbackLines(settings.scrollbackLines))
        )
        sessions.insert(session, at: 0)
        activeSessionID = session.id

        var updated = host
        updated.lastConnectedAt = Date()
        if let idx = hosts.firstIndex(where: { $0.id == host.id }) {
            hosts[idx] = updated
            persist()
        }

        session.connect(secret: secret) { [weak self] fingerprint in
            guard let self else { return }
            if let idx = self.hosts.firstIndex(where: { $0.id == host.id }) {
                self.hosts[idx].fingerprint = fingerprint
                self.persist()
            }
        }
    }

    func closeSession(_ session: LiveTerminalSession) {
        session.close()
        sessions.removeAll { $0.id == session.id }
        if activeSessionID == session.id {
            activeSessionID = nil
        }
    }

    func handleScenePhase(_ phase: ScenePhase) {
        switch phase {
        case .background:
            for session in sessions { session.handleSceneDidEnterBackground() }
        case .active:
            for session in sessions { session.handleSceneDidBecomeActive() }
        default:
            break
        }
    }
}
