import XCTest
@testable import PebrelCore

final class HostStoreTests: XCTestCase {
    func testWorkspaceStoreRoundTripAndDefaults() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("pebrel-store-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = WorkspaceStore(directory: dir)
        XCTAssertEqual(store.load(), PersistedWorkspace())

        var workspace = DemoWorkspace.sampleWorkspace()
        workspace.settings.themeName = "MintDark"
        workspace.settings.font = .mapleMono
        workspace.settings.fontSize = AppSettings.clampFontSize(40)
        XCTAssertEqual(workspace.settings.fontSize, AppSettings.maxFontSize)

        try store.save(workspace)
        let loaded = store.load()
        XCTAssertEqual(loaded, workspace)
        XCTAssertEqual(loaded.hosts[0].endpointLabel, "dev@10.0.4.18")
        XCTAssertEqual(loaded.hosts[1].endpointLabel, "ops@arm1.internal:2222")
    }

    func testModifierLatchAndValidation() {
        var mods = TerminalModifierState()
        XCTAssertEqual(mods.mask, 0)

        mods.ctrl.tap()
        XCTAssertEqual(mods.ctrl, .once)
        XCTAssertEqual(mods.mask, 2)
        mods.consumeOnce()
        XCTAssertEqual(mods.ctrl, .off)
        XCTAssertEqual(mods.mask, 0)

        mods.alt.doubleTap()
        XCTAssertEqual(mods.alt, .locked)
        mods.consumeOnce()
        XCTAssertEqual(mods.alt, .locked)
        XCTAssertEqual(mods.mask, 4)

        XCTAssertEqual(InputValidation.validateHost(host: "10.0.0.1", portText: "", username: "dev"), .success(22))
        XCTAssertEqual(InputValidation.validateHost(host: "10.0.0.1", portText: "2222", username: "dev"), .success(2222))
        XCTAssertEqual(InputValidation.validateHost(host: "bad host", portText: "22", username: "dev"), .failure(.emptyHost))
        XCTAssertEqual(InputValidation.validateHost(host: "10.0.0.1", portText: "0", username: "dev"), .failure(.invalidPort))
        XCTAssertEqual(InputValidation.validateHost(host: "10.0.0.1", portText: "22", username: " "), .failure(.emptyUsername))

        XCTAssertEqual(InputValidation.formatPairingCode("12a34-56789"), "1234-5678")
        XCTAssertEqual(InputValidation.pairingDigits("1234-5678"), "12345678")
        XCTAssertEqual(InputValidation.hidUsage(for: "c")?.hid, 0x06)
        XCTAssertEqual(InputValidation.hidUsage(for: "C")?.shifted, true)
        XCTAssertEqual(InputValidation.hidUsage(for: "C")?.unshifted, 0x63)
        XCTAssertEqual(InputValidation.hidUsage(for: "[")?.hid, 0x2F)
        XCTAssertFalse(InputValidation.isPrintableKeyText("UIKeyInputEscape"))
        XCTAssertFalse(InputValidation.isPrintableKeyText("\u{03}"))
        XCTAssertTrue(InputValidation.isPrintableKeyText("a"))
        XCTAssertEqual(AppSettings.clampScrollbackLines(99999), AppSettings.maxScrollbackLines)

        for fatal in ["AUTH", "KEY", "HOST_KEY_CHANGED", "TRUST_REJECTED", "INVALID_INPUT"] {
            XCTAssertFalse(InputValidation.allowsAutoReconnect(forSshError: fatal))
        }
        for transient in ["NETWORK", "TIMEOUT", "CHANNEL", "CLOSED", "UNKNOWN_HOST"] {
            XCTAssertTrue(InputValidation.allowsAutoReconnect(forSshError: transient))
        }
    }
}
