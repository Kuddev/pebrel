import AppKit
import Foundation

let destination = URL(fileURLWithPath: CommandLine.arguments[1])
let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let workspace = NSWorkspace.shared
var events = [[String: Any]]()

func record(_ event: String) {
    events.append(["event": event, "time": Date().timeIntervalSince1970,
                   "reducedMotion": workspace.accessibilityDisplayShouldReduceMotion])
    do {
        let data = try JSONSerialization.data(withJSONObject: events)
        try data.write(to: destination, options: .atomic)
    } catch {
        fputs("Cannot save the AppKit observation: \(error)\n", stderr)
        exit(1)
    }
}

let registration = workspace.notificationCenter.addObserver(
    forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification,
    object: nil, queue: .main
) { _ in record("notification") }
record("initial")
withExtendedLifetime(registration) { application.run() }
