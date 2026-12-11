import SwiftUI
import PebrelCore

struct DevicesView: View {
    @Bindable var model: AppModel
    @State private var segment = 0
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        NavigationStack {
            ZStack {
                Color(rgb: palette.pageBackground).ignoresSafeArea()
                VStack(spacing: 12) {
                    Picker("", selection: $segment) {
                        Text(L10n.sshHosts).tag(0)
                        Text(L10n.computers).tag(1)
                    }
                    .pickerStyle(.segmented)
                    .padding(.horizontal, 20)
                    .padding(.top, 4)

                    if segment == 0 {
                        hostsList
                    } else {
                        computersList
                    }
                }
            }
            .navigationTitle(L10n.devices)
            .navigationBarTitleDisplayMode(.large)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("screen.devices")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        model.activeSheet = segment == 0 ? .addHost : .connectComputer
                    } label: {
                        Image(systemName: "plus")
                    }
                    .accessibilityLabel(segment == 0 ? L10n.addSshHost : L10n.connectComputer)
                }
            }
        }
    }

    @ViewBuilder
    private var hostsList: some View {
        if model.hosts.isEmpty {
            ContentUnavailableView {
                Label(L10n.sshHosts, systemImage: "server.rack")
            } description: {
                Text(L10n.noHosts)
            } actions: {
                Button {
                    model.activeSheet = .addHost
                } label: {
                    Text(L10n.addSshHost)
                        .foregroundStyle(palette.isDark ? Color(rgb: palette.background) : Color.white)
                }
                .pebrelProminentActionButton(palette)
            }
            .padding(.bottom, 84)
        } else {
            List {
                ForEach(model.hosts) { host in
                    HostRowView(host: host, catalog: model.hostIcons) {
                        model.connectHost(host)
                    }
                    .listRowBackground(Color(rgb: palette.background))
                    .listRowInsets(EdgeInsets())
                    .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                        Button(role: .destructive) {
                            model.deleteHost(host)
                        } label: {
                            Label(L10n.delete, systemImage: "trash")
                        }
                        Button {
                            model.activeSheet = .editHost(host)
                        } label: {
                            Label(L10n.edit, systemImage: "pencil")
                        }
                        .tint(Color(rgb: palette.accent))
                    }
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .safeAreaPadding(.bottom, 92)
        }
    }

    @ViewBuilder
    private var computersList: some View {
        if model.computers.isEmpty {
            ContentUnavailableView {
                Label(L10n.computers, systemImage: "desktopcomputer")
            } description: {
                Text(L10n.noComputers)
            } actions: {
                Button {
                    model.activeSheet = .connectComputer
                } label: {
                    Text(L10n.connectComputer)
                        .foregroundStyle(palette.isDark ? Color(rgb: palette.background) : Color.white)
                }
                .pebrelProminentActionButton(palette)
            }
            .padding(.bottom, 84)
        } else {
            List {
                ForEach(model.computers) { computer in
                    ComputerRowView(computer: computer) {
                        model.activeSheet = .connectComputer
                    }
                    .listRowBackground(Color(rgb: palette.background))
                    .listRowInsets(EdgeInsets())
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .safeAreaPadding(.bottom, 92)
        }
    }
}
