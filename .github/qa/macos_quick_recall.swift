import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import Carbon
import Vision

func output(_ value: Any) {
    print(String(decoding: try! JSONSerialization.data(withJSONObject: value), as: UTF8.self))
}
func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value
}
var referencePath: String?
var referenceEvents: [[String: Any]] = []
func recordReference(_ event: String, _ status: OSStatus = noErr) {
    referenceEvents.append(["event": event, "status": status, "time": Date().timeIntervalSince1970])
    if let path = referencePath, let data = try? JSONSerialization.data(withJSONObject: referenceEvents) {
        try? data.write(to: URL(fileURLWithPath: path), options: .atomic)
    }
}
let referenceHandler: EventHandlerUPP = { _, event, _ in
    guard let event else { return OSStatus(eventNotHandledErr) }
    var identifier = EventHotKeyID()
    let status = GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
                                  nil, MemoryLayout<EventHotKeyID>.size, nil, &identifier)
    if status == noErr && identifier.id == 1 { recordReference("pressed") }
    return noErr
}
let args = CommandLine.arguments
if args.count < 3 { exit(2) }
let action = args[1]
if action == "reference" {
    referencePath = args[2]
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    var event = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
    var registration: EventHotKeyRef?
    var handler: EventHandlerRef?
    let installed = InstallEventHandler(GetApplicationEventTarget(), referenceHandler, 1, &event, nil, &handler)
    let referenceKey = args.count > 3 ? UInt32(args[3])! : UInt32(kVK_ANSI_P)
    let registered = RegisterEventHotKey(referenceKey, UInt32(controlKey | optionKey),
                                       EventHotKeyID(signature: 0x5042524c, id: 1),
                                       GetApplicationEventTarget(), 0, &registration)
    recordReference("registered", registered == noErr ? installed : registered)
    if installed != noErr || registered != noErr { exit(1) }
    app.run()
    if let registration { UnregisterEventHotKey(registration) }
    if let handler { RemoveEventHandler(handler) }
    exit(0)
}
let path = URL(fileURLWithPath: args[2]).resolvingSymlinksInPath().standardizedFileURL.path
func applications() -> [NSRunningApplication] {
    NSWorkspace.shared.runningApplications.filter {
        $0.bundleURL?.resolvingSymlinksInPath().standardizedFileURL.path == path
    }
}
func state() -> [String: Any] {
    let apps = applications()
    let pids = Set(apps.map { $0.processIdentifier })
    let all = CGWindowListCopyWindowInfo([.optionAll, .excludeDesktopElements], kCGNullWindowID)
        as? [[String: Any]] ?? []
    let windows: [[String: Any]] = all.compactMap { row in
        guard let pid = row[kCGWindowOwnerPID as String] as? Int32, pids.contains(pid),
              (row[kCGWindowLayer as String] as? Int) == 0,
              let bounds = row[kCGWindowBounds as String] as? [String: Double],
              (bounds["Width"] ?? 0) > 300, (bounds["Height"] ?? 0) > 200 else { return nil }
        return ["pid": pid, "id": row[kCGWindowNumber as String]!, "bounds": bounds,
                "onscreen": row[kCGWindowIsOnscreen as String] as? Bool ?? false]
    }
    let native: [[String: Any]] = apps.map { app in
        let ax = AXUIElementCreateApplication(app.processIdentifier)
        let axWindows = attribute(ax, kAXWindowsAttribute) as? [AXUIElement] ?? []
        return ["pid": app.processIdentifier, "active": app.isActive, "hidden": app.isHidden,
                "minimized": axWindows.map { attribute($0, kAXMinimizedAttribute) as? Bool ?? false }]
    }
    return ["applications": native, "windows": windows, "trusted": AXIsProcessTrusted(),
            "frontmostPID": NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0]
}
switch action {
case "state": output(state())
case "ocr":
    guard args.count == 4 else { exit(2) }
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = false
    request.recognitionLanguages = ["en-US"]
    try VNImageRequestHandler(url: URL(fileURLWithPath: args[3])).perform([request])
    output((request.results ?? []).compactMap { item -> [String: Any]? in
        guard let text = item.topCandidates(1).first?.string else { return nil }
        return ["text": text, "x": item.boundingBox.midX, "y": 1 - item.boundingBox.midY]
    })
case "click":
    guard args.count == 5, let x = Double(args[3]), let y = Double(args[4]) else { exit(2) }
    let point = CGPoint(x: x, y: y)
    for kind: CGEventType in [.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point, mouseButton: .left)?.post(tap: .cghidEventTap)
        usleep(50000)
    }
    output(["posted": true])
case "key":
    guard args.count == 5, let code = UInt16(args[3]), let flags = UInt64(args[4]) else { exit(2) }
    let source = CGEventSource(stateID: .hidSystemState)
    let modifiers: [(UInt64, CGKeyCode)] = [(1 << 18, 59), (1 << 19, 58), (1 << 17, 56), (1 << 20, 55)]
    var active: UInt64 = 0
    for (mask, modifier) in modifiers where flags & mask != 0 {
        active |= mask
        let event = CGEvent(keyboardEventSource: source, virtualKey: modifier, keyDown: true)
        event?.flags = CGEventFlags(rawValue: active)
        event?.post(tap: .cghidEventTap)
        usleep(25000)
    }
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)
        event?.flags = CGEventFlags(rawValue: flags)
        event?.post(tap: .cghidEventTap)
        usleep(60000)
    }
    for (mask, modifier) in modifiers.reversed() where flags & mask != 0 {
        active &= ~mask
        let event = CGEvent(keyboardEventSource: source, virtualKey: modifier, keyDown: false)
        event?.flags = CGEventFlags(rawValue: active)
        event?.post(tap: .cghidEventTap)
        usleep(25000)
    }
    output(["posted": true, "keyCode": code, "flags": flags])
case "activate":
    for app in applications() { _ = app.unhide(); _ = app.activate(options: [.activateAllWindows]) }
    output(state())
case "deactivate":
    let finder = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first
    output(["accepted": finder?.activate(options: [.activateAllWindows]) ?? false])
case "minimize":
    guard let app = applications().first else { exit(3) }
    let ax = AXUIElementCreateApplication(app.processIdentifier)
    let windows = attribute(ax, kAXWindowsAttribute) as? [AXUIElement] ?? []
    let results = windows.map { AXUIElementSetAttributeValue($0, kAXMinimizedAttribute as CFString, kCFBooleanTrue).rawValue }
    output(["results": results])
case "terminate":
    output(["accepted": applications().map { $0.terminate() }])
default: exit(2)
}
