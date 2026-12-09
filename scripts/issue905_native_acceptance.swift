import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

let args = CommandLine.arguments
let executable = args[1]
let output = URL(fileURLWithPath: args[2], isDirectory: true)
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
let config = output.appendingPathComponent("config", isDirectory: true)
try FileManager.default.createDirectory(at: config, withIntermediateDirectories: true)
func preferences(_ color: String) throws {
    let text = "tabs_position=top\napp_icon=\(color)\nfetch=0\nai_hooks=0\nrestore_tabs=0\nquick_terminal_hotkey=ctrl+`\n"
    try text.write(to: config.appendingPathComponent("pebrel_settings.txt"), atomically: true, encoding: .utf8)
}
try preferences("cobalt")
let process = Process()
process.executableURL = URL(fileURLWithPath: executable)
var environment = ProcessInfo.processInfo.environment
environment["PEBREL_CONFIG_DIR"] = config.path
environment["NEBULA_CONFIG_DIR"] = config.path
process.environment = environment
let log = output.appendingPathComponent("application.log")
FileManager.default.createFile(atPath: log.path, contents: nil)
let handle = try FileHandle(forWritingTo: log)
process.standardOutput = handle
process.standardError = handle
try process.run()
defer { process.terminate() }
func wait(_ seconds: Double) { RunLoop.current.run(until: Date().addingTimeInterval(seconds)) }
func run(_ program: String, _ arguments: [String]) throws {
    let p = Process(); p.executableURL = URL(fileURLWithPath: program); p.arguments = arguments
    try p.run(); p.waitUntilExit(); guard p.terminationStatus == 0 else { throw NSError(domain: program, code: Int(p.terminationStatus)) }
}
func attribute(_ element: AXUIElement, _ key: String) -> (AXError, CFTypeRef?) {
    var value: CFTypeRef?
    let result = AXUIElementCopyAttributeValue(element, key as CFString, &value)
    return (result, value)
}
func vector(_ element: AXUIElement, _ key: String) -> [Double]? {
    let (error, raw) = attribute(element, key)
    guard error == .success, let raw = raw else { return nil }
    let value = raw as! AXValue
    if key == kAXPositionAttribute { var point = CGPoint.zero; guard AXValueGetValue(value, .cgPoint, &point) else { return nil }; return [point.x, point.y] }
    var size = CGSize.zero; guard AXValueGetValue(value, .cgSize, &size) else { return nil }; return [size.width, size.height]
}
func capture(_ label: String) throws -> [[String: Any]] {
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    let windows = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == process.processIdentifier }
    var reports: [[String: Any]] = []
    for item in windows {
        guard let number = item[kCGWindowNumber as String] as? Int else { continue }
        reports.append(["number": number, "bounds": item[kCGWindowBounds as String] ?? [:], "name": item[kCGWindowName as String] ?? ""])
        try run("/usr/sbin/screencapture", ["-x", "-o", "-l", String(number), output.appendingPathComponent("\(label)-window-\(number).png").path])
    }
    let app = AXUIElementCreateApplication(process.processIdentifier)
    let (error, values) = attribute(app, kAXWindowsAttribute)
    var native: [[String: Any]] = []
    if let values = values as? [AXUIElement] {
        for window in values {
            var record: [String: Any] = [:]
            let (titleError, titleValue) = attribute(window, kAXTitleAttribute)
            if titleError == .success, let title = titleValue as? String { record["title"] = title }
            record["position"] = vector(window, kAXPositionAttribute)
            record["size"] = vector(window, kAXSizeAttribute)
            for (key, name) in [(kAXCloseButtonAttribute, "close"), (kAXMinimizeButtonAttribute, "minimize"), (kAXZoomButtonAttribute, "zoom")] {
                let (_, button) = attribute(window, key)
                if let button = button { let button = button as! AXUIElement; record[name] = ["position": vector(button, kAXPositionAttribute) ?? [], "size": vector(button, kAXSizeAttribute) ?? []] }
            }
            native.append(record)
        }
    }
    let report: [String: Any] = ["windows": reports, "native_windows": native, "ax_error": error.rawValue, "ax_trusted": AXIsProcessTrusted(), "event_post_access": CGPreflightPostEventAccess(), "frontmost_pid": NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1]
    try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys]).write(to: output.appendingPathComponent("\(label).json"))
    try run("/usr/sbin/screencapture", ["-x", output.appendingPathComponent("\(label)-desktop.png").path])
    return reports
}
wait(5)
let running = NSRunningApplication(processIdentifier: process.processIdentifier)
running?.activate(options: [.activateIgnoringOtherApps])
wait(1)
let ordinary = try capture("ordinary-cobalt")
guard !ordinary.isEmpty else { fatalError("Product did not show an ordinary window") }
let finder = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first
finder?.activate(options: [.activateIgnoringOtherApps])
wait(1)
let source = CGEventSource(stateID: .hidSystemState)
for down in [true, false] {
    let event = CGEvent(keyboardEventSource: source, virtualKey: 50, keyDown: down)
    event?.flags = .maskControl
    event?.post(tap: .cghidEventTap)
}
wait(3)
let quick = try capture("quick-from-finder")
let ordinaryNative = try Data(contentsOf: output.appendingPathComponent("ordinary-cobalt.json"))
let ordinaryReport = try JSONSerialization.jsonObject(with: ordinaryNative) as! [String: Any]
let ordinaryAccessibility = ordinaryReport["native_windows"] as? [[String: Any]] ?? []
let quickNative = try Data(contentsOf: output.appendingPathComponent("quick-from-finder.json"))
let quickReport = try JSONSerialization.jsonObject(with: quickNative) as! [String: Any]
let quickAccessibility = quickReport["native_windows"] as? [[String: Any]] ?? []
let oldPositions = Set(ordinaryAccessibility.compactMap { ($0["position"] as? [Double]).map { "\($0[0]),\($0[1])" } })
let createdWindows = quickAccessibility.filter {
    guard let position = $0["position"] as? [Double], position.count == 2 else { return false }
    return !oldPositions.contains("\(position[0]),\(position[1])")
}
guard quick.count > ordinary.count, !createdWindows.isEmpty else {
    fatalError("Control+` did not create an accessible native window")
}
let summary: [String: Any] = [
    "pid": process.processIdentifier,
    "ordinary_windows": ordinary.count,
    "after_shortcut_windows": quick.count,
    "shortcut_created_window": quick.count > ordinary.count,
    "ordinary_accessibility_windows": ordinaryAccessibility,
    "after_shortcut_accessibility_windows": quickAccessibility,
    "created_accessibility_windows": createdWindows,
    "event_post_access": CGPreflightPostEventAccess(),
    "ax_trusted": AXIsProcessTrusted()
]
try JSONSerialization.data(withJSONObject: summary, options: [.prettyPrinted, .sortedKeys]).write(to: output.appendingPathComponent("summary.json"))
