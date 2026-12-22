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

private final class SessionIOState: @unchecked Sendable {
    enum EnqueueResult {
        case scheduleDrain
        case buffered
        case cancelled
    }

    private static let maxPendingBytes = 262_144

    private let condition = NSCondition()
    private var handle: PebrelHandle = 0
    private var activeGeneration: UInt64 = 0
    private var closed = false
    private var pendingOutput = Data()
    private var pendingOutputGeneration: UInt64 = 0
    private var drainScheduled = false

    func beginGeneration() -> (handle: PebrelHandle, generation: UInt64) {
        condition.lock()
        activeGeneration &+= 1
        let gen = activeGeneration
        closed = false
        let stale = handle
        handle = 0
        pendingOutput.removeAll(keepingCapacity: false)
        pendingOutputGeneration = gen
        drainScheduled = false
        condition.broadcast()
        condition.unlock()
        return (stale, gen)
    }

    func installHandle(_ created: PebrelHandle, for gen: UInt64) -> Bool {
        condition.lock()
        let accepted = (activeGeneration == gen && !closed)
        if accepted {
            handle = created
        }
        condition.unlock()
        return accepted
    }

    func takeHandle(for gen: UInt64? = nil) -> PebrelHandle {
        condition.lock()
        let current: PebrelHandle
        if gen == nil || activeGeneration == gen {
            current = handle
            handle = 0
        } else {
            current = 0
        }
        condition.unlock()
        return current
    }

    func currentHandle() -> PebrelHandle {
        condition.lock()
        let current = handle
        condition.unlock()
        return current
    }

    func markClosed() -> (handle: PebrelHandle, generation: UInt64) {
        condition.lock()
        activeGeneration &+= 1
        let gen = activeGeneration
        closed = true
        let current = handle
        handle = 0
        pendingOutput.removeAll(keepingCapacity: false)
        drainScheduled = false
        condition.broadcast()
        condition.unlock()
        return (current, gen)
    }

    func enqueueOutput(_ bytes: UnsafeBufferPointer<UInt8>, generation gen: UInt64) -> EnqueueResult {
        condition.lock()
        while activeGeneration == gen && !closed && pendingOutput.count >= Self.maxPendingBytes {
            condition.wait()
        }
        guard activeGeneration == gen && !closed else {
            condition.unlock()
            return .cancelled
        }
        if pendingOutputGeneration != gen {
            pendingOutput.removeAll(keepingCapacity: true)
            pendingOutputGeneration = gen
        }
        pendingOutput.append(bytes)
        let shouldSchedule = !drainScheduled
        drainScheduled = true
        condition.unlock()
        return shouldSchedule ? .scheduleDrain : .buffered
    }

    func drainOutput(for gen: UInt64) -> Data {
        condition.lock()
        guard activeGeneration == gen && !closed else {
            condition.unlock()
            return Data()
        }
        drainScheduled = false
        guard pendingOutputGeneration == gen else {
            pendingOutput.removeAll(keepingCapacity: false)
            condition.broadcast()
            condition.unlock()
            return Data()
        }
        let data = pendingOutput
        pendingOutput = Data()
        condition.broadcast()
        condition.unlock()
        return data
    }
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
    private let ioState = SessionIOState()
    private var generation: UInt64 = 0
    private var closed = false
    private(set) var shouldAutoReconnect = false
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

    deinit {
        let stale = ioState.markClosed().handle
        if stale > 0 {
            DispatchQueue.global(qos: .utility).async {
                pebrel_string_free(pebrel_ssh_close(stale))
            }
        }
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

    func connect(secret: Data, isReconnect: Bool = false, onTrustFingerprint: @escaping (String) -> Void) {
        guard let host = hostProfile else { return }
        let started = ioState.beginGeneration()
        if started.handle > 0 {
            let stale = started.handle
            ioQueue.async {
                let err = pebrel_ssh_close(stale)
                pebrel_string_free(err)
            }
        }
        let gen = started.generation
        self.generation = gen
        self.cachedSecret = secret
        self.onTrustFingerprint = onTrustFingerprint
        self.closed = false
        self.shouldAutoReconnect = isReconnect
        self.state = isReconnect ? .reconnecting : .connecting
        self.statusMessage = isReconnect ? L10n.reconnecting : L10n.connecting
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
                self.dispatchMain(generation: gen) { session in
                    session.applyDisconnect(code: createErr)
                }
                return
            }

            guard self.ioState.installHandle(created, for: gen) else {
                pebrel_string_free(pebrel_ssh_close(created))
                return
            }

            self.runEventLoop(handle: created, generation: gen, host: host, initialGeom: initialGeom, mode: sessionMode)
        }
    }

    nonisolated private func dispatchMain(generation gen: UInt64, _ body: @escaping @MainActor (LiveTerminalSession) -> Void) {
        DispatchQueue.main.async { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.generation == gen, !self.closed else { return }
                body(self)
            }
        }
    }

    nonisolated private func releaseHandle(for generation: UInt64) {
        let stale = ioState.takeHandle(for: generation)
        if stale > 0 {
            pebrel_string_free(pebrel_ssh_close(stale))
        }
    }

    func applyConnected() {
        state = .connected
        shouldAutoReconnect = true
        statusMessage = nil
    }

    func applyEOF(exitStatus: Int32) {
        // Rust uses -1 when the channel closed without an exit-status message.
        if hostProfile?.sessionMode == .standard, exitStatus != -1 {
            shouldAutoReconnect = false
        }
        state = .disconnected
        statusMessage = lastError ?? L10n.disconnected
    }

    func applyWriteFailure(code: String) {
        // CLOSED can race with a successful shell exit. Let the reader drain output
        // and decide reconnect eligibility before transitioning to disconnected.
        guard state == .connected else { return }
        lastError = InputValidation.sshErrorSummary(code, chinese: L10n.isChinese)
    }

    func applyDisconnect(code: String) {
        state = .disconnected
        if !InputValidation.allowsAutoReconnect(forSshError: code) {
            shouldAutoReconnect = false
        }
        lastError = InputValidation.sshErrorSummary(code, chinese: L10n.isChinese)
        statusMessage = lastError
    }

    private func drainPendingOutput(generation gen: UInt64) {
        guard generation == gen, !closed else { return }
        let chunk = ioState.drainOutput(for: gen)
        guard !chunk.isEmpty else { return }
        if let reply = grid.feed(chunk), !reply.isEmpty {
            send(reply)
        }
        _ = grid.snapshot(accumulateForCanvas: true)
        updatePreviewLines()
        onGridUpdated?()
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
                releaseHandle(for: gen)
                dispatchMain(generation: gen) { session in
                    session.applyDisconnect(code: code)
                }
                return
            }
            guard let rawEvent else {
                releaseHandle(for: gen)
                dispatchMain(generation: gen) { session in
                    session.state = .disconnected
                    session.statusMessage = L10n.disconnected
                }
                return
            }
            let event = String(cString: rawEvent)
            pebrel_string_free(rawEvent)
            if event == "stage:NETWORK" {
                dispatchMain(generation: gen) { session in
                    session.statusMessage = L10n.t("正在连接主机…", "Connecting to host…")
                }
                continue
            }
            if event == "stage:AUTHENTICATING" {
                dispatchMain(generation: gen) { session in
                    session.statusMessage = L10n.t("正在验证身份…", "Authenticating…")
                }
                continue
            }
            if event.hasPrefix("verify:") {
                let fp = String(event.dropFirst("verify:".count))
                dispatchMain(generation: gen) { session in
                    session.state = .awaitingHostKey
                    session.pendingHostKey = HostKeyPrompt(hostTitle: host.displayTitle, endpoint: host.endpointLabel, fingerprint: fp)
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
                    releaseHandle(for: gen)
                    dispatchMain(generation: gen) { session in
                        session.applyDisconnect(code: code)
                    }
                    return
                }
                // Strict FIFO on main queue guarantees .connected runs before any readLoop chunk.
                dispatchMain(generation: gen) { session in
                    session.applyConnected()
                    session.pendingHostKey = nil
                    let current = session.ioState.currentHandle()
                    if current == handle {
                        let g = session.viewportGeometry
                        session.sendRemoteResize(handle: current, columns: g.columns, rows: g.rows, cellW: g.cellW, cellH: g.cellH)
                    }
                }
                self.readLoop(handle: handle, generation: gen)
                return
            }
            if event.hasPrefix("error:") {
                let code = String(event.dropFirst("error:".count))
                releaseHandle(for: gen)
                dispatchMain(generation: gen) { session in
                    session.applyDisconnect(code: code)
                }
                return
            }
        }
    }

    nonisolated private func readLoop(handle: PebrelHandle, generation gen: UInt64) {
        var buffer = [UInt8](repeating: 0, count: 16384)
        while true {
            var count: Int = 0
            var err = pebrel_ssh_read(handle, false, &buffer, buffer.count, &count)
            if err != nil || count == 0 {
                var exitStatus: Int32 = -1
                if err == nil {
                    // The worker publishes its outcome before EOF; closing removes the handle.
                    err = pebrel_ssh_await_exit(handle, &exitStatus)
                }
                let code = err.map { String(cString: $0) }
                pebrel_string_free(err)
                releaseHandle(for: gen)
                dispatchMain(generation: gen) { [exitStatus] session in
                    session.drainPendingOutput(generation: gen)
                    if let code {
                        session.applyDisconnect(code: code)
                    } else {
                        session.applyEOF(exitStatus: exitStatus)
                    }
                }
                return
            }
            let enqueueResult: SessionIOState.EnqueueResult = buffer.withUnsafeBufferPointer { raw in
                let slice = UnsafeBufferPointer(start: raw.baseAddress, count: count)
                return ioState.enqueueOutput(slice, generation: gen)
            }
            switch enqueueResult {
            case .scheduleDrain:
                dispatchMain(generation: gen) { session in
                    session.drainPendingOutput(generation: gen)
                }
            case .buffered:
                break
            case .cancelled:
                releaseHandle(for: gen)
                return
            }
        }
    }

    func answerHostKey(accept: Bool) {
        let current = ioState.currentHandle()
        let fp = pendingHostKey?.fingerprint
        pendingHostKey = nil
        if accept, let fp {
            hostProfile?.fingerprint = fp
            onTrustFingerprint?(fp)
        } else if !accept {
            shouldAutoReconnect = false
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
        let current = ioState.currentHandle()
        guard current > 0, state == .connected else { return }
        let gen = generation
        writeQueue.async { [weak self] in
            guard let self, self.ioState.currentHandle() == current else { return }
            let code = Self.writeInput(data) { pebrel_ssh_write(current, $0) }
            if let code {
                self.dispatchMain(generation: gen) { session in
                    session.applyWriteFailure(code: code)
                }
            }
        }
    }

    nonisolated static func writeInput(
        _ data: Data, write: (PebrelBytes) -> UnsafeMutablePointer<CChar>?
    ) -> String? {
        data.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return nil }
            var offset = 0
            while offset < data.count {
                let chunk = min(8192, data.count - offset)
                let bytes = PebrelBytes(data: base.advanced(by: offset), len: chunk)
                if let err = write(bytes) {
                    defer { pebrel_string_free(err) }
                    return String(cString: err)
                }
                offset += chunk
            }
            return nil
        }
    }

    func resize(columns: UInt16, rows: UInt16, cellW: UInt16, cellH: UInt16) {
        viewportGeometry = (columns, rows, cellW, cellH)
        _ = pebrel_vt_resize(grid.handle, columns, rows, cellW, cellH)
        let current = ioState.currentHandle()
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
        connect(secret: cachedSecret, isReconnect: true, onTrustFingerprint: onTrust)
    }

    func handleSceneDidEnterBackground() {
        guard !isDemo, state == .connected, backgroundTask == .invalid else { return }
        backgroundTask = UIApplication.shared.beginBackgroundTask(withName: "PebrelSSHGrace") { [weak self] in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self?.endBackgroundTask()
                }
            }
        }
    }

    func handleSceneDidBecomeActive() {
        endBackgroundTask()
        if !isDemo, state == .disconnected, shouldAutoReconnect, hostProfile != nil, !closed {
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
        let closedState = ioState.markClosed()
        generation = closedState.generation
        closed = true
        shouldAutoReconnect = false
        endBackgroundTask()
        if closedState.handle > 0 {
            ioQueue.async {
                let err = pebrel_ssh_close(closedState.handle)
                pebrel_string_free(err)
            }
        }
        if !cachedSecret.isEmpty {
            cachedSecret.resetBytes(in: 0..<cachedSecret.count)
            cachedSecret.removeAll()
        }
        state = .disconnected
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
