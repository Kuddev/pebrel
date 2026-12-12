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

        let tabBar = app.tabBars.firstMatch
        XCTAssertTrue(tabBar.waitForExistence(timeout: 15))
        let devicesTab = tabBar.buttons["设备"]
        XCTAssertTrue(devicesTab.waitForExistence(timeout: 5))
        capture(app, name: "pebrel-workspace-\(deviceName)-MintLight-zh")

        devicesTab.tap()
        XCTAssertTrue(app.descendants(matching: .any)["screen.devices"].firstMatch.waitForExistence(timeout: 5))
        capture(app, name: "pebrel-devices-\(deviceName)-MintLight-zh")

        tabBar.buttons["设置"].tap()
        XCTAssertTrue(app.descendants(matching: .any)["screen.settings"].firstMatch.waitForExistence(timeout: 5))
        capture(app, name: "pebrel-settings-\(deviceName)-MintLight-zh")

        tabBar.buttons["工作区"].tap()
        let newButton = app.buttons["workspace.new"]
        XCTAssertTrue(newButton.waitForExistence(timeout: 5))
        newButton.tap()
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
        let tabBar = app.tabBars.firstMatch
        XCTAssertTrue(tabBar.waitForExistence(timeout: 15))
        XCTAssertTrue(tabBar.buttons["Workspace"].waitForExistence(timeout: 5))
        capture(app, name: "pebrel-workspace-\(deviceName)-MintDark-en")
    }

    func testOnboardingAndHostIconPicker() throws {
        let app = XCUIApplication()
        app.launchArguments = ["-screen=onboarding", "-theme=MintLight", "-AppleLanguages", "(zh-Hans)"]
        app.launch()

        let onboardingSsh = app.buttons["onboarding.ssh"]
        XCTAssertTrue(onboardingSsh.waitForExistence(timeout: 15))
        XCTAssertTrue(app.buttons["onboarding.computer"].exists)
        XCTAssertTrue(app.buttons["onboarding.later"].exists)
        // iOS intentionally omits local phone terminal on onboarding too.
        XCTAssertFalse(app.staticTexts["手机本地终端"].exists)
        XCTAssertFalse(app.staticTexts["Phone terminal"].exists)
        capture(app, name: "pebrel-onboarding-\(deviceName)-MintLight-zh")

        onboardingSsh.tap()
        let iconTrigger = app.buttons["host.icon.trigger"]
        XCTAssertTrue(iconTrigger.waitForExistence(timeout: 5))
        iconTrigger.tap()

        let ubuntuIcon = app.buttons["host.icon.ubuntu"]
        XCTAssertTrue(ubuntuIcon.waitForExistence(timeout: 5))
        capture(app, name: "pebrel-hosticons-\(deviceName)-MintLight-zh")

        ubuntuIcon.tap()
        let dismissed = NSPredicate(format: "exists == false")
        expectation(for: dismissed, evaluatedWith: ubuntuIcon)
        waitForExpectations(timeout: 5)
        XCTAssertTrue(iconTrigger.waitForExistence(timeout: 5))
        XCTAssertEqual(iconTrigger.value as? String, "Ubuntu")
    }
}
