import XCTest
import PebrelCore
@testable import Pebrel

final class NativeTests: XCTestCase {
    func testTerminalCellsKeepColorAndGraphemes() throws {
        let grid = try XCTUnwrap(TerminalGrid())
        XCTAssertNotNil(grid.feed(Data("\u{1b}[38;2;21;67;89m中e\u{301}\u{1b}[0m".utf8)))
        XCTAssertTrue(grid.snapshot().contains(0))
        let row = grid.rows[0]
        XCTAssertEqual(row.string(at: row.cells[0]), "中")
        XCTAssertEqual(row.cells[0].foreground, 0x154359)
        XCTAssertEqual(row.cells[0].width, 2)
        XCTAssertEqual(row.cells[1].width, 0)
        XCTAssertEqual(row.string(at: row.cells[2]), "e\u{301}")
    }

    func testKeyAndPasteEncoders() throws {
        let grid = try XCTUnwrap(TerminalGrid())
        let ctrlC = grid.encodeKey(hid: 0x06, mods: 2, text: "\u{03}", unshifted: 0x63)
        XCTAssertEqual(ctrlC, Data([0x03]))
        let esc = grid.encodeKey(hid: 0x29, mods: 0, text: "UIKeyInputEscape")
        XCTAssertEqual(esc, Data([0x1B]))
        let pasted = grid.encodePaste("ls -la")
        XCTAssertTrue(String(decoding: pasted, as: UTF8.self).contains("ls -la"))

        // Verify background snapshot accumulation preserves dirty rows for the canvas.
        XCTAssertNotNil(grid.feed(Data("hello\r\n".utf8)))
        XCTAssertTrue(grid.snapshot(accumulateForCanvas: true).contains(0))
        XCTAssertTrue(grid.snapshot(accumulateForCanvas: false).contains(0))

        // Verify pebrel_vt_wheel emits arrow/mouse bytes on alternate screen (tmux/vim).
        XCTAssertNotNil(grid.feed(Data("\u{1b}[?1049h".utf8)))
        let wheelUp = grid.wheel(lines: -1, cellX: 1, cellY: 1)
        XCTAssertFalse(wheelUp.isEmpty)
    }

    func testCreateAndCloseSSHSession() {
        var id: Int64 = 0
        let empty = PebrelBytes(data: nil, len: 0)
        let error = pebrel_ssh_create("127.0.0.1", 1, "test", empty, "", empty, &id)
        defer { pebrel_string_free(error) }
        XCTAssertNil(error)
        XCTAssertGreaterThan(id, 0)
        XCTAssertNil(pebrel_ssh_close(id))
    }

    @MainActor
    private func makeSession(mode: SshSessionMode) -> LiveTerminalSession {
        let host = HostProfile(name: "Local", host: "127.0.0.1", port: 1, username: "test", sessionMode: mode)
        let rgb = RGB(packed: 0x102030)
        let palette = Palette(
            background: rgb,
            foreground: RGB(packed: 0xFFFFFF),
            muted: rgb,
            accent: rgb,
            selected: rgb,
            line: rgb,
            red: rgb,
            ansi: Array(repeating: rgb, count: 16)
        )
        return LiveTerminalSession(
            hostProfile: host,
            title: host.displayTitle,
            subtitle: host.endpointLabel,
            state: .disconnected,
            palette: palette
        )
    }

    @MainActor
    func testStandardShellExitDoesNotRestartOnActivation() {
        for status in [Int32(0), 7] {
            let session = makeSession(mode: .standard)
            session.applyConnected()
            XCTAssertTrue(session.shouldAutoReconnect)
            session.applyEOF(exitStatus: status)
            XCTAssertFalse(session.shouldAutoReconnect)
            session.handleSceneDidBecomeActive()
            XCTAssertEqual(session.state, .disconnected)
            XCTAssertEqual(session.statusMessage, L10n.disconnected)
        }
    }

    @MainActor
    func testMissingExitStatusNetworkFailureAndTmuxKeepReconnectEligibility() {
        let shell = makeSession(mode: .standard)
        shell.applyConnected()
        shell.applyEOF(exitStatus: -1)
        XCTAssertTrue(shell.shouldAutoReconnect)
        shell.applyConnected()
        shell.applyDisconnect(code: "NETWORK")
        XCTAssertEqual(shell.state, .disconnected)
        XCTAssertTrue(shell.shouldAutoReconnect)

        let tmux = makeSession(mode: .persistentTmux)
        tmux.applyConnected()
        tmux.applyEOF(exitStatus: 0)
        XCTAssertTrue(tmux.shouldAutoReconnect)
    }

    @MainActor
    func testInputFailureStopsAtFailedChunkAndDoesNotPreemptShellExit() throws {
        let data = Data(repeating: 65, count: 16385)
        var lengths: [Int] = []
        XCTAssertNil(LiveTerminalSession.writeInput(data) { bytes in
            lengths.append(bytes.len)
            return nil
        })
        XCTAssertEqual(lengths, [8192, 8192, 1])

        lengths.removeAll()
        let error = LiveTerminalSession.writeInput(data) { bytes in
            lengths.append(bytes.len)
            // An invalid handle returns an owned CLOSED error without opening a connection.
            return lengths.count == 2 ? pebrel_ssh_write(-1, bytes) : nil
        }
        XCTAssertEqual(lengths, [8192, 8192])
        XCTAssertEqual(error, "CLOSED")

        let session = makeSession(mode: .standard)
        session.applyConnected()
        session.applyWriteFailure(code: try XCTUnwrap(error))
        XCTAssertNotNil(session.lastError)
        XCTAssertEqual(session.state, .connected)
        session.applyEOF(exitStatus: 7)
        XCTAssertEqual(session.statusMessage, session.lastError)
        XCTAssertFalse(session.shouldAutoReconnect)
    }

    @MainActor
    func testReconnectPreservesStateAndFatalDisconnectBlocksAutoReconnect() {
        let session = makeSession(mode: .persistentTmux)
        // Before any successful connection, foreground activation must not auto-reconnect.
        session.handleSceneDidBecomeActive()
        XCTAssertEqual(session.state, .disconnected)
        XCTAssertFalse(session.shouldAutoReconnect)

        // Explicit reconnect keeps .reconnecting status instead of overwriting with .connecting.
        session.connect(secret: Data(), isReconnect: true) { _ in }
        XCTAssertEqual(session.state, .reconnecting)
        XCTAssertEqual(session.statusMessage, L10n.reconnecting)
        XCTAssertTrue(session.shouldAutoReconnect)

        // Fatal auth disconnect clears auto-reconnect eligibility and blocks foreground reconnect.
        session.applyDisconnect(code: "AUTH")
        XCTAssertEqual(session.state, .disconnected)
        XCTAssertFalse(session.shouldAutoReconnect)
        session.handleSceneDidBecomeActive()
        XCTAssertEqual(session.state, .disconnected)

        // Rejecting an unknown host key also disables auto-reconnect.
        session.connect(secret: Data(), isReconnect: true) { _ in }
        XCTAssertTrue(session.shouldAutoReconnect)
        session.pendingHostKey = HostKeyPrompt(hostTitle: "Local", endpoint: "test@127.0.0.1:1", fingerprint: "SHA256:test")
        session.answerHostKey(accept: false)
        XCTAssertNil(session.pendingHostKey)
        XCTAssertFalse(session.shouldAutoReconnect)

        // Closing cancels reconnect eligibility and returns to .disconnected.
        session.close()
        XCTAssertEqual(session.state, .disconnected)
        XCTAssertFalse(session.shouldAutoReconnect)
        session.handleSceneDidBecomeActive()
        XCTAssertEqual(session.state, .disconnected)
    }

    @MainActor
    func testLegacyWorkspaceUpgradeDoesNotReopenOnboardingAfterDeletingLastHost() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("pebrel-upgrade-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = WorkspaceStore(directory: dir)
        let host = HostProfile(name: "atlas", host: "10.0.0.5", port: 22, username: "dev", icon: "ubuntu")
        try store.save(PersistedWorkspace(hosts: [host], computers: [], settings: AppSettings(), connectionOnboardingCompleted: false))

        let model = AppModel(store: store)
        XCTAssertFalse(model.shouldShowOnboarding)
        XCTAssertTrue(model.connectionOnboardingCompleted)

        model.deleteHost(host)
        XCTAssertTrue(model.hosts.isEmpty)
        XCTAssertFalse(model.shouldShowOnboarding)
        XCTAssertTrue(store.load().connectionOnboardingCompleted)
    }

    func testAllHostIconGlyphsResolveToNormalizedUnclippedVectorPaths() throws {
        let catalog = HostIconCatalog.fallback
        XCTAssertEqual(catalog.icons.count, 20)
        for icon in catalog.icons {
            let path = try XCTUnwrap(
                HostGlyphPathCache.unitPath(for: icon.glyph),
                "Missing CoreText glyph path for host icon '\(icon.id)'"
            )
            let bounds = path.boundingBoxOfPath
            XCTAssertGreaterThan(bounds.width, 0.3, "Icon '\(icon.id)' width unexpectedly tiny")
            XCTAssertGreaterThan(bounds.height, 0.3, "Icon '\(icon.id)' height unexpectedly tiny")
            XCTAssertGreaterThanOrEqual(bounds.minX, -0.52, "Icon '\(icon.id)' clipped/offset left")
            XCTAssertLessThanOrEqual(bounds.maxX, 0.52, "Icon '\(icon.id)' clipped/offset right")
            XCTAssertGreaterThanOrEqual(bounds.minY, -0.52, "Icon '\(icon.id)' clipped/offset top")
            XCTAssertLessThanOrEqual(bounds.maxY, 0.52, "Icon '\(icon.id)' clipped/offset bottom")
        }
    }
}
