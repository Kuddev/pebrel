import SwiftUI
import PebrelCore

@main
struct PebrelApp: App {
    @State private var model = AppModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            MainShellView(model: model)
                .onChange(of: scenePhase) { _, phase in
                    model.handleScenePhase(phase)
                }
        }
    }
}

struct MainShellView: View {
    @Bindable var model: AppModel
    @Environment(\.colorScheme) private var systemScheme

    var body: some View {
        let activePalette = model.palette
        Group {
            if let session = model.activeSession {
                TerminalSessionView(model: model, session: session) {
                    model.activeSessionID = nil
                }
            } else if model.shouldShowOnboarding {
                OnboardingView(
                    hostIcons: model.hostIcons,
                    onComputer: { model.activeSheet = .connectComputer },
                    onSshHost: { model.activeSheet = .addHost },
                    onLater: { model.completeOnboarding() }
                )
            } else {
                mainTabs
            }
        }
        .environment(\.pebrelPalette, activePalette)
        .tint(Color(rgb: activePalette.accent))
        .preferredColorScheme(model.settings.followSystem ? nil : (activePalette.isDark ? .dark : .light))
        .onAppear {
            model.updateSystemAppearance(isDark: systemScheme == .dark)
        }
        .onChange(of: systemScheme) { _, next in
            model.updateSystemAppearance(isDark: next == .dark)
        }
        .sheet(item: $model.activeSheet, onDismiss: {
            if let next = model.pendingSheet {
                model.pendingSheet = nil
                model.activeSheet = next
            }
        }) { sheet in
            switch sheet {
            case .newConnection:
                NewConnectionSheet(
                    onComputer: { model.pendingSheet = .connectComputer },
                    onSshHost: { model.pendingSheet = .addHost },
                    onDeployRelay: { model.pendingSheet = .deployRelay }
                )
                .environment(\.pebrelPalette, activePalette)
                .tint(Color(rgb: activePalette.accent))
            case .addHost:
                HostFormSheet(catalog: model.hostIcons) { host, secret, connectNow in
                    model.upsertHost(host, secret: secret)
                    if connectNow { model.connectHost(host, overrideSecret: secret) }
                }
                .environment(\.pebrelPalette, activePalette)
                .tint(Color(rgb: activePalette.accent))
            case .editHost(let existing):
                HostFormSheet(existing: existing, catalog: model.hostIcons) { host, secret, connectNow in
                    model.upsertHost(host, secret: secret)
                    if connectNow { model.connectHost(host, overrideSecret: secret) }
                }
                .environment(\.pebrelPalette, activePalette)
                .tint(Color(rgb: activePalette.accent))
            case .connectComputer:
                ConnectComputerSheet()
                    .environment(\.pebrelPalette, activePalette)
                    .tint(Color(rgb: activePalette.accent))
            case .deployRelay:
                DeployRelaySheet(hosts: model.hosts) { host in
                    model.connectHost(host)
                }
                .environment(\.pebrelPalette, activePalette)
                .tint(Color(rgb: activePalette.accent))
            }
        }
    }

    @ViewBuilder
    private var mainTabs: some View {
        if #available(iOS 18.0, *) {
            TabView(selection: $model.destination) {
                Tab(
                    MainDestination.workspace.label,
                    systemImage: MainDestination.workspace.systemImage,
                    value: MainDestination.workspace
                ) {
                    WorkspaceView(model: model)
                }

                Tab(
                    MainDestination.devices.label,
                    systemImage: MainDestination.devices.systemImage,
                    value: MainDestination.devices
                ) {
                    DevicesView(model: model)
                }

                Tab(
                    MainDestination.settings.label,
                    systemImage: MainDestination.settings.systemImage,
                    value: MainDestination.settings
                ) {
                    SettingsView(model: model)
                }
            }
        } else {
            TabView(selection: $model.destination) {
                WorkspaceView(model: model)
                    .tabItem {
                        Label(MainDestination.workspace.label, systemImage: MainDestination.workspace.systemImage)
                    }
                    .tag(MainDestination.workspace)

                DevicesView(model: model)
                    .tabItem {
                        Label(MainDestination.devices.label, systemImage: MainDestination.devices.systemImage)
                    }
                    .tag(MainDestination.devices)

                SettingsView(model: model)
                    .tabItem {
                        Label(MainDestination.settings.label, systemImage: MainDestination.settings.systemImage)
                    }
                    .tag(MainDestination.settings)
            }
        }
    }
}
