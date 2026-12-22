import XCTest
import PebrelCore
@testable import Pebrel

final class DemoWorkspaceIsolationTests: XCTestCase {
    @MainActor
    func testWorkspacePreviewOpensOnlyTransientSessions() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = WorkspaceStore(directory: directory)
        let model = AppModel(store: store)
        model.completeOnboarding()
        model.openDemoSession()

        let active = try XCTUnwrap(model.activeSession)
        XCTAssertTrue(active.isDemo)
        XCTAssertTrue(model.hosts.isEmpty)
        XCTAssertTrue(model.computers.isEmpty)
        XCTAssertEqual(store.load(), PersistedWorkspace(connectionOnboardingCompleted: true))

        model.updateFontSize(18)
        let reopened = AppModel(store: store)
        XCTAssertTrue(reopened.isWorkspaceEmpty)
        XCTAssertNil(reopened.activeSession)
        XCTAssertFalse(reopened.shouldShowOnboarding)
        XCTAssertEqual(reopened.settings.fontSize, 18)
    }

    @MainActor
    func testFullDemoKeepsDeviceFixturesInMemoryOnly() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = WorkspaceStore(directory: directory)
        let demo = DemoWorkspace.sampleWorkspace()
        // A saved device can share a fixture ID. Only devices actually injected are transient.
        let host = HostProfile(
            id: try XCTUnwrap(demo.hosts.first).id,
            name: "Saved", host: "saved.invalid", username: "test"
        )
        let computer = PairedComputer(
            id: try XCTUnwrap(demo.computers.first).id,
            name: "Saved", address: "saved.invalid"
        )
        for saved in [
            PersistedWorkspace(connectionOnboardingCompleted: true),
            PersistedWorkspace(hosts: [host], connectionOnboardingCompleted: true),
            PersistedWorkspace(computers: [computer], connectionOnboardingCompleted: true)
        ] {
            try store.save(saved)
            let model = AppModel(store: store)
            model.loadDemoData()
            XCTAssertEqual(model.hosts, saved.hosts.isEmpty ? demo.hosts : saved.hosts)
            XCTAssertEqual(model.computers, saved.computers.isEmpty ? demo.computers : saved.computers)
            XCTAssertTrue(try XCTUnwrap(model.sessions.first).isDemo)

            let addedHost = HostProfile(name: "New", host: "new.invalid", username: "test")
            let addedComputer = PairedComputer(id: "new", name: "New", address: "new.invalid")
            model.hosts.append(addedHost)
            model.computers.append(addedComputer)
            model.updateFontSize(18)

            var expected = saved
            expected.hosts.append(addedHost)
            expected.computers.append(addedComputer)
            expected.settings.fontSize = 18
            XCTAssertEqual(store.load(), expected)
        }
    }
}
