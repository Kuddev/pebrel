import AppKit
import ApplicationServices
import Foundation

// Exercise the native setting so AppKit sends its documented display-options notification.
let args = CommandLine.arguments
if args.count != 2 || !["true", "false"].contains(args[1]) { exit(2) }
let requested = args[1] == "true"
let application = NSApplication.shared
application.setActivationPolicy(.accessory)
application.finishLaunching()
var report: [String: Any] = ["requested": requested, "trusted": AXIsProcessTrusted()]

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value
}

func label(_ element: AXUIElement) -> String {
    var parts = [kAXTitleAttribute, kAXDescriptionAttribute, kAXHelpAttribute]
        .compactMap { attribute(element, $0) as? String }
    if let title = attribute(element, kAXTitleUIElementAttribute), CFGetTypeID(title) == AXUIElementGetTypeID() {
        let titleElement = title as! AXUIElement
        parts += [kAXTitleAttribute, kAXValueAttribute].compactMap { attribute(titleElement, $0) as? String }
    }
    return parts.joined(separator: " ")
}

func locate(_ root: AXUIElement) -> (AXUIElement?, [[String: String]]) {
    var queue = (attribute(root, kAXWindowsAttribute) as? [AXUIElement] ?? []).map { ($0, 0) }
    var cursor = 0
    var visible: [[String: String]] = []
    while cursor < queue.count && cursor < 3000 {
        let (element, depth) = queue[cursor]
        cursor += 1
        let role = attribute(element, kAXRoleAttribute) as? String ?? ""
        let title = label(element)
        if visible.count < 240 {
            visible.append(["role": role, "label": String(title.prefix(160)), "depth": String(depth),
                            "identifier": attribute(element, kAXIdentifierAttribute) as? String ?? ""])
        }
        if [kAXCheckBoxRole, "AXSwitch"].contains(role), title.lowercased().contains("reduce motion") {
            return (element, visible)
        }
        if depth < 36, let children = attribute(element, kAXChildrenAttribute) as? [AXUIElement] {
            queue.append(contentsOf: children.map { ($0, depth + 1) })
        }
    }
    return (nil, visible)
}

func emit(_ status: Int32) -> Never {
    if let bytes = try? JSONSerialization.data(withJSONObject: report) {
        print(String(decoding: bytes, as: UTF8.self))
    }
    exit(status)
}

let isNewSystem = ProcessInfo.processInfo.operatingSystemVersion.majorVersion >= 26
let panels = isNewSystem ? ["Motion", "Display"] : ["Display"]
var target: AXUIElement?
var settings: NSRunningApplication?
var attempts: [[String: Any]] = []
for panel in panels {
    let url = URL(string: "x-apple.systempreferences:com.apple.Accessibility-Settings.extension?\(panel)")!
    let opened = NSWorkspace.shared.open(url)
    let deadline = Date().addingTimeInterval(12)
    var controls: [[String: String]] = []
    while Date() < deadline && target == nil {
        settings = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.systempreferences").first
        if let settings {
            let app = AXUIElementCreateApplication(settings.processIdentifier)
            AXUIElementSetMessagingTimeout(app, 0.25)
            let result = locate(app)
            target = result.0
            controls = result.1
        }
        if target == nil { RunLoop.current.run(until: Date().addingTimeInterval(0.25)) }
    }
    attempts.append(["panel": panel, "opened": opened, "controls": controls])
    if target != nil { break }
}
report["attempts"] = attempts
guard let target, let previous = attribute(target, kAXValueAttribute) as? NSNumber else {
    report["error"] = "Reduce motion native switch was not found"
    emit(1)
}
report["attempts"] = attempts.map { ["panel": $0["panel"]!, "opened": $0["opened"]!] }
report["label"] = label(target)
report["previous"] = previous.boolValue
if previous.boolValue != requested {
    let result = AXUIElementPerformAction(target, kAXPressAction as CFString)
    report["pressStatus"] = result.rawValue
    if result != .success {
        report["error"] = "Native switch press was rejected"
        emit(1)
    }
}
let applied = Date().addingTimeInterval(6)
var actual = previous.boolValue
while Date() < applied {
    actual = (attribute(target, kAXValueAttribute) as? NSNumber)?.boolValue ?? actual
    if actual == requested { break }
    RunLoop.current.run(until: Date().addingTimeInterval(0.1))
}
report["switchValue"] = actual
report["appKitReducedMotion"] = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
_ = settings?.hide()
if actual != requested { report["error"] = "Native switch did not reach the requested state" }
emit(actual == requested ? 0 : 1)
