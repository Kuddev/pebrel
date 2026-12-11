import XCTest

final class TerminalCapture: XCTestCase {
    private var deviceName: String {
        ProcessInfo.processInfo.environment["SIMULATOR_DEVICE_NAME"] ?? "iPhone"
    }

    private func capture(_ app: XCUIApplication, name: String) {
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    func testTerminal() throws {
        let app = XCUIApplication()
        app.launchArguments = ["-capture", "-screen=terminal", "-theme=MintLight", "-AppleLanguages", "(en)"]
        app.launch()
        let grid = app.descendants(matching: .any)["terminal.grid"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 15))
        XCTAssertTrue((grid.value as? String)?.contains("Cargo.toml") == true)
        capture(app, name: "terminal-\(deviceName)-MintLight-default-en")
    }

    func testWorkspaceAndDockNavigation() throws {
        let app = XCUIApplication()
        app.launchArguments = ["-demo", "-screen=workspace", "-theme=MintLight", "-AppleLanguages", "(zh-Hans)"]
        app.launch()

        let dockDevices = app.buttons["dock.tab.devices"]
        XCTAssertTrue(dockDevices.waitForExistence(timeout: 15))
        capture(app, name: "pebrel-workspace-\(deviceName)-MintLight-zh")

        dockDevices.tap()
        XCTAssertTrue(app.descendants(matching: .any)["screen.devices"].firstMatch.waitForExistence(timeout: 5))
        capture(app, name: "pebrel-devices-\(deviceName)-MintLight-zh")

        app.buttons["dock.tab.settings"].tap()
        XCTAssertTrue(app.descendants(matching: .any)["screen.settings"].firstMatch.waitForExistence(timeout: 5))
        capture(app, name: "pebrel-settings-\(deviceName)-MintLight-zh")

        app.buttons["dock.new"].tap()
        XCTAssertTrue(app.buttons["new.connect.ssh"].waitForExistence(timeout: 5))
        // iOS intentionally omits local shell.
        XCTAssertFalse(app.staticTexts["本地终端"].exists)
        XCTAssertFalse(app.staticTexts["Local terminal"].exists)
        capture(app, name: "pebrel-newconnection-\(deviceName)-MintLight-zh")
    }

    func testWorkspaceDarkTheme() throws {
        let app = XCUIApplication()
        app.launchArguments = ["-demo", "-screen=workspace", "-theme=MintDark", "-AppleLanguages", "(en)"]
        app.launch()
        XCTAssertTrue(app.buttons["dock.tab.workspace"].waitForExistence(timeout: 15))
        capture(app, name: "pebrel-workspace-\(deviceName)-MintDark-en")
    }
}
