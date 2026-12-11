import Foundation
import Observation
import UIKit
import PebrelCore

struct HostKeyPrompt: Identifiable, Equatable {
    let id = UUID()
    let hostTitle: String
    let endpoint: String
    let fingerprint: String
}

@MainActor
@Observable
final class LiveTerminalSession: Identifiable {
    let id: String
    private(set) var hostProfile: HostProfile?
    var title: String
    var subtitle: String
    var cwd: String
    var state: SessionConnectionState
    var statusMessage: String?
    var pendingHostKey: HostKeyPrompt?
    var isDemo: Bool
    var previewLines: [String]
    var lastError: String?

    let grid: TerminalGrid
    private let ioQueue = DispatchQueue(label: "io.github.kuddev.pebrel.ssh.io", qos: .userInitiated, attributes: .concurrent)
    private let writeQueue = DispatchQueue(label: "io.github.kuddev.pebrel.ssh.write", qos: .userInitiated)
    private var handle: PebrelHandle = 0
    private var generation: UInt64 = 0
    private var closed = false
    private var backgroundTask: UIBackgroundTaskIdentifier = .invalid
    private var cachedSecret: Data = Data()
    private var viewportGeometry: (columns: UInt16, rows: UInt16, cellW: UInt16, cellH: UInt16) = (48, 24, 8, 16)
    private var onTrustFingerprint: ((String) -> Void)?
    var onGridUpdated: (() -> Void)?

    init(
        id: String = UUID().uuidString,
        hostProfile: HostProfile? = nil,
        title: String,
        subtitle: String,
        cwd: String = "~",
        state: SessionConnectionState = .connecting,
        isDemo: Bool = false,
        previewLines: [String] = [],
        palette: Palette,
        history: UInt16 = 2000
    ) {
        self.id = id
        self.hostProfile = hostProfile
        self.title = title
        self.subtitle = subtitle
        self.cwd = cwd
        self.state = state
        self.isDemo = isDemo
        self.previewLines = previewLines
        let clampedHistory = UInt16(AppSettings.clampScrollbackLines(Int(history)))
        self.grid = TerminalGrid(columns: 48, height: 24, history: clampedHistory) ?? TerminalGrid(columns: 48, height: 24, history: 500)!
        self.grid.apply(palette)
    }

    func feedTranscript(_ lines: [String]) {
        for line in lines {
            _ = grid.feed(Data(line.utf8))
        }
        _ = grid.snapshot(accumulateForCanvas: true)
        updatePreviewLines()
        onGridUpdated?()
    }

    func applyPalette(_ palette: Palette) {
        grid.apply(palette)
        onGridUpdated?()
    }

    func connect(secret: Data, onTrustFingerprint: @escaping (String) -> Void) {
        guard let host = hostProfile else { return }
        generation &+= 1
        let gen = generation
        self.cachedSecret = secret
        self.onTrustFingerprint = onTrustFingerprint
        self.closed = false
        self.state = .connecting
        self.statusMessage = L10n.connecting
        self.lastError = nil

        let hostName = host.host
        let port = host.port
        let user = host.username
        let fingerprint = host.fingerprint ?? ""
        let useKey = host.authMethod == .privateKey
        let initialGeom = viewportGeometry
        let sessionMode = host.sessionMode

        ioQueue.async { [weak self] in
            guard let self else { return }
            var created: PebrelHandle = 0
            let createErr: String? = secret.withUnsafeBytes { raw in
                let ptr = raw.bindMemory(to: UInt8.self).baseAddress
                let empty = PebrelBytes(data: nil, len: 0)
                let cred = PebrelBytes(data: ptr, len: secret.count)
                let password = useKey ? empty : cred
                let privateKey = useKey ? cred : empty
                let err = pebrel_ssh_create(hostName, port, user, password, fingerprint, privateKey, &created)
                defer { pebrel_string_free(err) }
                return err.map { String(cString: $0) }
            }
            if let createErr {
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .disconnected
                    self.lastError = InputValidation.sshErrorSummary(createErr, chinese: L10n.isChinese)
                    self.statusMessage = self.lastError
                }
                return
            }

            let accepted = DispatchSemaphore(value: 0)
            var keepRunning = false
            Task { @MainActor in
                if self.generation == gen && !self.closed {
                    self.handle = created
                    keepRunning = true
                }
                accepted.signal()
            }
            accepted.wait()
            if !keepRunning {
                pebrel_string_free(pebrel_ssh_close(created))
                return
            }

            self.runEventLoop(handle: created, generation: gen, host: host, initialGeom: initialGeom, mode: sessionMode)
        }
    }

    nonisolated private func runEventLoop(
        handle: PebrelHandle,
        generation gen: UInt64,
        host: HostProfile,
        initialGeom: (columns: UInt16, rows: UInt16, cellW: UInt16, cellH: UInt16),
        mode: SshSessionMode
    ) {
        while true {
            var rawEvent: UnsafeMutablePointer<CChar>?
            let err = pebrel_ssh_next_event(handle, &rawEvent)
            if let err {
                let code = String(cString: err)
                pebrel_string_free(err)
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .disconnected
                    self.lastError = InputValidation.sshErrorSummary(code, chinese: L10n.isChinese)
                    self.statusMessage = self.lastError
                }
                return
            }
            guard let rawEvent else { return }
            let event = String(cString: rawEvent)
            pebrel_string_free(rawEvent)
            if event == "stage:NETWORK" {
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.statusMessage = L10n.t("正在连接主机…", "Connecting to host…")
                }
                continue
            }
            if event == "stage:AUTHENTICATING" {
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.statusMessage = L10n.t("正在验证身份…", "Authenticating…")
                }
                continue
            }
            if event.hasPrefix("verify:") {
                let fp = String(event.dropFirst("verify:".count))
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .awaitingHostKey
                    self.pendingHostKey = HostKeyPrompt(hostTitle: host.displayTitle, endpoint: host.endpointLabel, fingerprint: fp)
                }
                continue
            }
            if event == "connected" {
                let geom = PebrelGeometry(
                    columns: UInt32(max(20, Int(initialGeom.columns))),
                    rows: UInt32(max(8, Int(initialGeom.rows))),
                    width: UInt32(initialGeom.columns) * UInt32(initialGeom.cellW),
                    height: UInt32(initialGeom.rows) * UInt32(initialGeom.cellH)
                )
                let openErr: UnsafeMutablePointer<CChar>?
                if mode == .persistentTmux {
                    openErr = pebrel_ssh_open_pty_exec(handle, "command -v tmux >/dev/null 2>&1 && exec tmux new-session -A -s pebrel || exec \"${SHELL:-/bin/sh}\" -l", geom)
                } else {
                    openErr = pebrel_ssh_open_shell(handle, geom)
                }
                if let openErr {
                    let code = String(cString: openErr)
                    pebrel_string_free(openErr)
                    Task { @MainActor in
                        guard self.generation == gen, !self.closed else { return }
                        self.state = .disconnected
                        self.lastError = InputValidation.sshErrorSummary(code, chinese: L10n.isChinese)
                        self.statusMessage = self.lastError
                    }
                    return
                }
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .connected
                    self.statusMessage = nil
                    self.pendingHostKey = nil
                    // Sync the actual measured viewport size after handshake completes.
                    let g = self.viewportGeometry
                    self.sendRemoteResize(handle: handle, columns: g.columns, rows: g.rows, cellW: g.cellW, cellH: g.cellH)
                }
                self.readLoop(handle: handle, generation: gen)
                return
            }
            if event.hasPrefix("error:") {
                let code = String(event.dropFirst("error:".count))
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .disconnected
                    self.lastError = InputValidation.sshErrorSummary(code, chinese: L10n.isChinese)
                    self.statusMessage = self.lastError
                }
                return
            }
        }
    }

    nonisolated private func readLoop(handle: PebrelHandle, generation gen: UInt64) {
        var buffer = [UInt8](repeating: 0, count: 16384)
        while true {
            var count: Int = 0
            let err = pebrel_ssh_read(handle, false, &buffer, buffer.count, &count)
            if let err {
                let code = String(cString: err)
                pebrel_string_free(err)
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .disconnected
                    self.lastError = InputValidation.sshErrorSummary(code, chinese: L10n.isChinese)
                    self.statusMessage = self.lastError
                }
                return
            }
            if count == 0 {
                Task { @MainActor in
                    guard self.generation == gen, !self.closed else { return }
                    self.state = .disconnected
                    self.statusMessage = L10n.disconnected
                }
                return
            }
            let chunk = Data(buffer.prefix(count))
            Task { @MainActor in
                guard self.generation == gen, !self.closed else { return }
                if let reply = self.grid.feed(chunk), !reply.isEmpty {
                    self.send(reply)
                }
                _ = self.grid.snapshot(accumulateForCanvas: true)
                self.updatePreviewLines()
                self.onGridUpdated?()
            }
        }
    }

    func answerHostKey(accept: Bool) {
        let current = handle
        let fp = pendingHostKey?.fingerprint
        pendingHostKey = nil
        if accept, let fp {
            hostProfile?.fingerprint = fp
            onTrustFingerprint?(fp)
        }
        guard current > 0 else { return }
        writeQueue.async {
            let err = pebrel_ssh_answer_host_key(current, accept)
            pebrel_string_free(err)
        }
    }

    func send(_ data: Data) {
        guard !data.isEmpty else { return }
        if isDemo {
            if let text = String(data: data, encoding: .utf8) {
                let echo = text.replacingOccurrences(of: "\r", with: "\r\n")
                _ = grid.feed(Data(echo.utf8))
                _ = grid.snapshot(accumulateForCanvas: true)
                updatePreviewLines()
                onGridUpdated?()
            }
            return
        }
        let current = handle
        guard current > 0, state == .connected else { return }
        writeQueue.async {
            data.withUnsafeBytes { raw in
                guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return }
                var offset = 0
                while offset < data.count {
                    let chunk = min(8192, data.count - offset)
                    let bytes = PebrelBytes(data: base.advanced(by: offset), len: chunk)
                    let err = pebrel_ssh_write(current, bytes)
                    pebrel_string_free(err)
                    offset += chunk
                }
            }
        }
    }

    func resize(columns: UInt16, rows: UInt16, cellW: UInt16, cellH: UInt16) {
        viewportGeometry = (columns, rows, cellW, cellH)
        _ = pebrel_vt_resize(grid.handle, columns, rows, cellW, cellH)
        let current = handle
        guard !isDemo, current > 0, state == .connected else { return }
        sendRemoteResize(handle: current, columns: columns, rows: rows, cellW: cellW, cellH: cellH)
    }

    private func sendRemoteResize(handle: PebrelHandle, columns: UInt16, rows: UInt16, cellW: UInt16, cellH: UInt16) {
        let geom = PebrelGeometry(columns: UInt32(columns), rows: UInt32(rows),
                                  width: UInt32(columns) * UInt32(cellW),
                                  height: UInt32(rows) * UInt32(cellH))
        writeQueue.async {
            let err = pebrel_ssh_resize(handle, geom)
            pebrel_string_free(err)
        }
    }

    func reconnect() {
        guard !isDemo, hostProfile != nil, let onTrust = onTrustFingerprint else { return }
        closeNativeHandle()
        connect(secret: cachedSecret, onTrustFingerprint: onTrust)
    }

    func handleSceneDidEnterBackground() {
        guard !isDemo, state == .connected, backgroundTask == .invalid else { return }
        backgroundTask = UIApplication.shared.beginBackgroundTask(withName: "PebrelSSHGrace") { [weak self] in
            Task { @MainActor in
                self?.endBackgroundTask()
            }
        }
    }

    func handleSceneDidBecomeActive() {
        endBackgroundTask()
        if !isDemo, state == .disconnected, hostProfile != nil, !closed {
            state = .reconnecting
            statusMessage = L10n.reconnecting
            reconnect()
        }
    }

    private func endBackgroundTask() {
        if backgroundTask != .invalid {
            UIApplication.shared.endBackgroundTask(backgroundTask)
            backgroundTask = .invalid
        }
    }

    func close() {
        generation &+= 1
        closed = true
        endBackgroundTask()
        closeNativeHandle()
        if !cachedSecret.isEmpty {
            cachedSecret.resetBytes(in: 0..<cachedSecret.count)
            cachedSecret.removeAll()
        }
        state = .disconnected
    }

    private func closeNativeHandle() {
        let current = handle
        handle = 0
        guard current > 0 else { return }
        ioQueue.async {
            let err = pebrel_ssh_close(current)
            pebrel_string_free(err)
        }
    }

    private func updatePreviewLines() {
        let lines = grid.rows.compactMap { row -> String? in
            let text = row.cells.map { row.string(at: $0) }.joined().trimmingCharacters(in: .whitespaces)
            return text.isEmpty ? nil : text
        }
        if !lines.isEmpty {
            previewLines = Array(lines.suffix(5))
        }
    }
}
