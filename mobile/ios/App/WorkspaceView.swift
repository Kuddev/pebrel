import SwiftUI
import PebrelCore

struct WorkspaceView: View {
    @Bindable var model: AppModel
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        NavigationStack {
            ZStack {
                Color(rgb: palette.pageBackground).ignoresSafeArea()
                if model.isWorkspaceEmpty {
                    emptyView
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 24) {
                            sessionsSection
                            hostsSection
                            computersSection
                        }
                        .padding(.horizontal, 20)
                        .padding(.top, 8)
                        .padding(.bottom, 24)
                    }
                }
            }
            .navigationTitle(L10n.workspace)
            .navigationBarTitleDisplayMode(.large)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("screen.workspace")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        model.activeSheet = .newConnection
                    } label: {
                        Image(systemName: "plus")
                    }
                    .accessibilityLabel(L10n.newConnection)
                    .accessibilityIdentifier("workspace.new")
                }
            }
        }
    }

    private var emptyView: some View {
        VStack(spacing: 18) {
            ContentUnavailableView {
                Label(L10n.emptyTitle, systemImage: "terminal")
            } description: {
                Text(L10n.emptyMessage)
            } actions: {
                Button {
                    model.activeSheet = .connectComputer
                } label: {
                    Label(L10n.connectComputer, systemImage: "desktopcomputer")
                        .foregroundStyle(palette.isDark ? Color(rgb: palette.background) : Color.white)
                        .frame(minWidth: 200)
                }
                .pebrelProminentActionButton(palette)
                .controlSize(.large)

                Button {
                    model.activeSheet = .addHost
                } label: {
                    Label(L10n.addSshHost, systemImage: "server.rack")
                        .frame(minWidth: 200)
                }
                .pebrelSecondaryActionButton()
                .controlSize(.large)

                Button(L10n.previewDemo) {
                    model.openDemoSession()
                }
                .font(.footnote)
                .foregroundStyle(Color(rgb: palette.muted))
                .padding(.top, 4)
            }
        }
    }

    private var sessionsSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeaderRow(
                title: L10n.sessions,
                count: model.sessions.count,
                actionTitle: nil,
                action: nil
            )
            if model.sessions.isEmpty {
                HStack(spacing: 14) {
                    Image(systemName: "terminal")
                        .font(.title3)
                        .foregroundStyle(Color(rgb: palette.accent))
                        .frame(width: 40, height: 40)
                        .background(Color(rgb: palette.selected), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    Text(L10n.noSessions)
                        .font(.subheadline)
                        .foregroundStyle(Color(rgb: palette.muted))
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
                .pebrelCardSurface(palette)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 14) {
                        ForEach(model.sessions) { session in
                            SessionThumbnailCard(session: session, fontName: model.settings.font.rawValue) {
                                model.activeSessionID = session.id
                            }
                            .contextMenu {
                                Button(role: .destructive) {
                                    model.closeSession(session)
                                } label: {
                                    Label(L10n.closeSession, systemImage: "xmark.circle")
                                }
                            }
                        }
                    }
                    .padding(.vertical, 2)
                }
            }
        }
    }

    private var hostsSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeaderRow(
                title: L10n.sshHosts,
                count: model.hosts.count,
                actionTitle: L10n.devices
            ) {
                model.destination = .devices
            }
            if model.hosts.isEmpty {
                Text(L10n.noHosts)
                    .font(.subheadline)
                    .foregroundStyle(Color(rgb: palette.muted))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
                    .pebrelCardSurface(palette)
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(model.hosts.enumerated()), id: \.element.id) { index, host in
                        HostRowView(host: host, catalog: model.hostIcons) {
                            model.connectHost(host)
                        }
                        .contextMenu {
                            Button { model.connectHost(host) } label: { Label(L10n.connect, systemImage: "play") }
                            Button { model.activeSheet = .editHost(host) } label: { Label(L10n.edit, systemImage: "pencil") }
                            Button(role: .destructive) { model.deleteHost(host) } label: { Label(L10n.delete, systemImage: "trash") }
                        }
                        if index < model.hosts.count - 1 {
                            Divider()
                                .overlay(Color(rgb: palette.line, opacity: 0.7))
                                .padding(.leading, 56)
                        }
                    }
                }
                .pebrelCardSurface(palette)
            }
        }
    }

    private var computersSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeaderRow(
                title: L10n.computers,
                count: model.computers.count,
                actionTitle: L10n.connectComputer
            ) {
                model.activeSheet = .connectComputer
            }
            if model.computers.isEmpty {
                Text(L10n.noComputers)
                    .font(.subheadline)
                    .foregroundStyle(Color(rgb: palette.muted))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
                    .pebrelCardSurface(palette)
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(model.computers.enumerated()), id: \.element.id) { index, computer in
                        ComputerRowView(computer: computer) {
                            model.activeSheet = .connectComputer
                        }
                        if index < model.computers.count - 1 {
                            Divider()
                                .overlay(Color(rgb: palette.line, opacity: 0.7))
                                .padding(.leading, 56)
                        }
                    }
                }
                .pebrelCardSurface(palette)
            }
        }
    }
}

struct SectionHeaderRow: View {
    let title: String
    let count: Int
    let actionTitle: String?
    let action: (() -> Void)?
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(title)
                .font(.headline)
                .foregroundStyle(Color(rgb: palette.foreground))
            Text("\(count)")
                .font(.caption.monospacedDigit())
                .foregroundStyle(Color(rgb: palette.muted))
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(Color(rgb: palette.selected), in: Capsule())
            Spacer()
            if let actionTitle, let action {
                Button(actionTitle, action: action)
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(Color(rgb: palette.accent))
            }
        }
    }
}

struct SessionThumbnailCard: View {
    let session: LiveTerminalSession
    let fontName: String
    let onTap: () -> Void
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        Button(action: onTap) {
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(Array(session.previewLines.prefix(5).enumerated()), id: \.offset) { _, line in
                        Text(line)
                            .font(.custom(fontName, size: 9.5))
                            .foregroundStyle(Color(rgb: palette.foreground))
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                    Spacer(minLength: 0)
                }
                .padding(11)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .background(Color(rgb: palette.background))

                Divider().overlay(Color(rgb: palette.line, opacity: 0.75))

                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(statusColor)
                            .frame(width: 7, height: 7)
                        Text(session.title)
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(Color(rgb: palette.foreground))
                            .lineLimit(1)
                    }
                    HStack(spacing: 5) {
                        Text(statusLabel)
                            .font(.caption2.weight(.medium))
                            .foregroundStyle(statusColor)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                        Text("·")
                            .font(.caption2)
                            .foregroundStyle(Color(rgb: palette.muted))
                        Text(session.cwd)
                            .font(.caption2.monospaced())
                            .foregroundStyle(Color(rgb: palette.muted))
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 9)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color(rgb: palette.selected, opacity: palette.isDark ? 0.55 : 0.42))
            }
            .frame(width: 178, height: 174)
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .strokeBorder(Color(rgb: palette.line), lineWidth: 0.85)
            )
            .shadow(color: Color.black.opacity(palette.isDark ? 0.28 : 0.06), radius: 8, x: 0, y: 3)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("session.card.\(session.id)")
    }

    private var statusColor: Color {
        switch session.state {
        case .connected: return Color(rgb: palette.statusGreen)
        case .connecting, .reconnecting, .awaitingHostKey: return Color(rgb: palette.statusYellow)
        case .disconnected: return Color(rgb: palette.red)
        }
    }

    private var statusLabel: String {
        switch session.state {
        case .connected: return L10n.connected
        case .connecting, .awaitingHostKey: return L10n.connecting
        case .reconnecting: return L10n.t("重连中", "Reconnecting")
        case .disconnected: return L10n.disconnected
        }
    }
}

struct HostRowView: View {
    let host: HostProfile
    var catalog: HostIconCatalog = .fallback
    let onTap: () -> Void
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 12) {
                HostSymbolView(
                    iconID: host.icon,
                    catalog: catalog,
                    size: 20,
                    tint: Color(rgb: palette.accent)
                )
                .frame(width: 34, height: 34)
                .background(Color(rgb: palette.selected), in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                VStack(alignment: .leading, spacing: 2) {
                    Text(host.displayTitle)
                        .font(.body.weight(.medium))
                        .foregroundStyle(Color(rgb: palette.foreground))
                        .lineLimit(1)
                    Text(host.endpointLabel)
                        .font(.caption.monospaced())
                        .foregroundStyle(Color(rgb: palette.muted))
                        .lineLimit(1)
                }

                Spacer()

                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Color(rgb: palette.muted))
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

struct ComputerRowView: View {
    let computer: PairedComputer
    let onTap: () -> Void
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 12) {
                Image(systemName: "desktopcomputer")
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(computer.online ? Color(rgb: palette.accent) : Color(rgb: palette.muted))
                    .frame(width: 34, height: 34)
                    .background(Color(rgb: palette.selected), in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                VStack(alignment: .leading, spacing: 2) {
                    Text(computer.name)
                        .font(.body.weight(.medium))
                        .foregroundStyle(Color(rgb: palette.foreground))
                        .lineLimit(1)
                    HStack(spacing: 6) {
                        Circle()
                            .fill(computer.online ? Color(rgb: palette.statusGreen) : Color(rgb: palette.muted))
                            .frame(width: 6, height: 6)
                        Text(computer.online ? L10n.online : L10n.offline)
                            .font(.caption)
                            .foregroundStyle(computer.online ? Color(rgb: palette.statusGreen) : Color(rgb: palette.muted))
                        Text("· \(computer.address)")
                            .font(.caption)
                            .foregroundStyle(Color(rgb: palette.muted))
                            .lineLimit(1)
                    }
                }

                Spacer()

                if computer.sessionCount > 0 {
                    Text("\(computer.sessionCount)")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(Color(rgb: palette.accent))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color(rgb: palette.selected), in: Capsule())
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
