import AppKit
import CoreGraphics
import Foundation
import Vision

let args = CommandLine.arguments
func output(_ object: Any) {
    let bytes = try! JSONSerialization.data(withJSONObject: object)
    print(String(decoding: bytes, as: UTF8.self))
}

func axValue(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value
}

func axElement(_ value: CFTypeRef?) -> AXUIElement? {
    guard let value, CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
    return (value as! AXUIElement)
}

func axDescription(_ element: AXUIElement) -> [String: Any] {
    var result: [String: Any] = [:]
    var id: pid_t = 0
    if AXUIElementGetPid(element, &id) == .success { result["pid"] = id }
    for name in [kAXRoleAttribute, kAXSubroleAttribute, kAXTitleAttribute] {
        if let string = axValue(element, name) as? String { result[name] = String(string.prefix(120)) }
    }
    if (result[kAXRoleAttribute] as? String) == kAXTextFieldRole,
       let value = axValue(element, kAXValueAttribute) as? String {
        result[kAXValueAttribute] = String(value.prefix(120))
    }
    if let value = axValue(element, kAXPositionAttribute), CFGetTypeID(value) == AXValueGetTypeID() {
        var point = CGPoint.zero
        if AXValueGetValue(value as! AXValue, .cgPoint, &point) {
            result["position"] = [point.x, point.y]
        }
    }
    if let value = axValue(element, kAXSizeAttribute), CFGetTypeID(value) == AXValueGetTypeID() {
        var size = CGSize.zero
        if AXValueGetValue(value as! AXValue, .cgSize, &size) { result["size"] = [size.width, size.height] }
    }
    if let mini = axValue(element, kAXMinimizedAttribute) as? Bool { result["minimized"] = mini }
    return result
}

func hitAt(_ point: CGPoint) -> [String: Any] {
    var item: AXUIElement?
    let status = AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &item)
    var report: [String: Any] = ["status": status.rawValue, "point": [point.x, point.y]]
    if let item { report["element"] = axDescription(item) }
    return report
}

func desktopWindows(_ pid: pid_t) -> [[String: Any]] {
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
        as? [[String: Any]] ?? []
    let front = NSWorkspace.shared.frontmostApplication?.processIdentifier
    return windows.compactMap { window in
        guard let owner = window[kCGWindowOwnerPID as String] as? Int32,
              let layer = window[kCGWindowLayer as String] as? Int,
              let ownerName = window[kCGWindowOwnerName as String] as? String else { return nil }
        let isPanelService = ownerName.lowercased().contains("panel")
        guard (owner == pid || owner == front || isPanelService) && (-1...20).contains(layer) else { return nil }
        return ["pid": owner, "owner": ownerName, "layer": layer, "id": window[kCGWindowNumber as String] ?? 0,
                "title": window[kCGWindowName as String] ?? "", "bounds": window[kCGWindowBounds as String] ?? [:]]
    }
}

func desktopState(_ pid: pid_t) -> [String: Any] {
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 0.5)
    let windows = axValue(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
    let focused = axElement(axValue(app, kAXFocusedWindowAttribute)).map(axDescription)
    return ["cg": desktopWindows(pid), "ax": windows.map(axDescription),
            "focused": focused.map { $0 as Any } ?? NSNull(), "trusted": AXIsProcessTrusted()]
}

final class ReferenceWindow: NSObject, NSApplicationDelegate, NSWindowDelegate {
    let path: URL
    let compact: Bool
    var observations: [[String: Any]] = []
    var window: NSWindow?
    var panel: NSOpenPanel?

    init(_ path: URL, compact: Bool) {
        self.path = path
        self.compact = compact
    }

    func record(_ event: String, selected: String? = nil) {
        observations.append(["event": event, "visible": window?.isVisible ?? false,
                            "minimized": window?.isMiniaturized ?? false,
                            "panelVisible": panel?.isVisible ?? false, "selected": selected ?? ""])
        if let data = try? JSONSerialization.data(withJSONObject: observations) { try? data.write(to: path, options: .atomic) }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let rect = compact ? NSRect(x: 8, y: 8, width: 245, height: 174)
                           : NSRect(x: 140, y: 180, width: 520, height: 300)
        let win = NSWindow(contentRect: rect,
                           styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        win.title = "Media acceptance control"
        win.isReleasedWhenClosed = false
        win.delegate = self
        let button = NSButton(title: "Choose video", target: self, action: #selector(choose(_:)))
        button.frame = NSRect(x: 170, y: 110, width: 180, height: 38)
        win.contentView?.addSubview(button)
        window = win
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        record("window-opened")
        Timer.scheduledTimer(withTimeInterval: 70, repeats: false) { _ in NSApp.terminate(nil) }
    }

    func windowDidMiniaturize(_ notification: Notification) { record("did-minimize") }
    func windowDidDeminiaturize(_ notification: Notification) { record("did-restore") }

    @objc func choose(_ sender: Any?) {
        record("button-pressed")
        let open = NSOpenPanel()
        open.canChooseFiles = true
        open.canChooseDirectories = false
        open.allowsMultipleSelection = false
        open.prompt = "Select a terminal background video"
        panel = open
        record("panel-created")
        open.begin { response in
            self.record(response == .OK ? "selected" : "cancelled", selected: open.url?.path)
        }
        Timer.scheduledTimer(withTimeInterval: 0.6, repeats: false) { _ in self.record("panel-state") }
    }
}

if args.count == 3 && ["reference", "focusReference"].contains(args[1]) {
    let reference = ReferenceWindow(URL(fileURLWithPath: args[2]), compact: args[1] == "focusReference")
    let application = NSApplication.shared
    application.setActivationPolicy(.regular)
    application.delegate = reference
    withExtendedLifetime(reference) { application.run() }
    exit(0)
}
if args.count == 2 && args[1] == "motion" {
    output(["reducedMotion": NSWorkspace.shared.accessibilityDisplayShouldReduceMotion])
    exit(0)
}
if args.count == 2 && args[1] == "desktop" {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    app.finishLaunching()
    let win = NSWindow(contentRect: NSRect(x: 120, y: 150, width: 320, height: 240),
                       styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    win.title = "Media QA control"
    win.isReleasedWhenClosed = false
    win.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    RunLoop.current.run(until: Date().addingTimeInterval(0.5))
    let wasVisible = win.isVisible
    win.miniaturize(nil)
    RunLoop.current.run(until: Date().addingTimeInterval(1))
    let mini = win.isMiniaturized
    win.deminiaturize(nil)
    RunLoop.current.run(until: Date().addingTimeInterval(0.5))
    let restored = win.isVisible && !win.isMiniaturized
    let panel = NSOpenPanel()
    panel.begin { _ in }
    RunLoop.current.run(until: Date().addingTimeInterval(2))
    output(["visible": wasVisible, "minimized": mini, "restored": restored,
            "nativePanelVisible": panel.isVisible, "axTrusted": AXIsProcessTrusted(),
            "finder": !NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").isEmpty,
            "dock": !NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").isEmpty,
            "reduceMotion": NSWorkspace.shared.accessibilityDisplayShouldReduceMotion])
    panel.cancel(nil)
    win.close()
    exit(0)
}
guard args.count >= 3, let pid = Int32(args[2]),
      let app = NSRunningApplication(processIdentifier: pid) else { exit(2) }
func click(_ point: CGPoint, count: Int = 1) {
    guard let move = CGEvent(mouseEventSource: nil, mouseType: .mouseMoved,
                             mouseCursorPosition: point, mouseButton: .left) else { exit(4) }
    move.post(tap: .cghidEventTap)
    usleep(50000)
    for index in 1...count {
        for kind: CGEventType in [.leftMouseDown, .leftMouseUp] {
            guard let event = CGEvent(mouseEventSource: nil, mouseType: kind,
                                      mouseCursorPosition: point, mouseButton: .left) else { exit(4) }
            event.setIntegerValueField(.mouseEventClickState, value: Int64(index))
            event.post(tap: .cghidEventTap)
            usleep(35000)
        }
    }
}
switch args[1] {
case "state":
    output(desktopState(pid))
case "press":
    guard args.count == 5, let x = Float(args[3]), let y = Float(args[4]) else { exit(2) }
    var element: AXUIElement?
    var status = AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), x, y, &element)
    var owner: pid_t = 0
    var pressed = false
    if let element, AXUIElementGetPid(element, &owner) == .success, owner == pid,
       (axValue(element, kAXRoleAttribute) as? String) == kAXButtonRole {
        status = AXUIElementPerformAction(element, kAXPressAction as CFString)
        pressed = status == .success
    }
    output(["pressed": pressed, "status": status.rawValue, "element": element.map { axDescription($0) as Any } ?? NSNull()])
case "confirmPanel":
    let ax = AXUIElementCreateApplication(pid)
    let windows = axValue(ax, kAXWindowsAttribute) as? [AXUIElement] ?? []
    let panel = windows.first {
        let subrole = axValue($0, kAXSubroleAttribute) as? String ?? ""
        return (axValue($0, kAXTitleAttribute) as? String) == "Open" || subrole.lowercased().contains("dialog")
    }
    guard let panel, let button = axElement(axValue(panel, kAXDefaultButtonAttribute)) else {
        output(["pressed": false, "defaultButton": NSNull()])
        break
    }
    let enabled = axValue(button, kAXEnabledAttribute) as? Bool ?? false
    let pressed = enabled && AXUIElementPerformAction(button, kAXPressAction as CFString) == .success
    output(["pressed": pressed, "enabled": enabled, "defaultButton": axDescription(button)])
case "window":
    let list = CGWindowListCopyWindowInfo([.optionAll, .excludeDesktopElements], kCGNullWindowID)
        as? [[String: Any]] ?? []
    let relevant = list.filter {
        ($0[kCGWindowOwnerPID as String] as? Int32) == pid &&
        ($0[kCGWindowLayer as String] as? Int) == 0
    }
    let largest = relevant.filter {
        guard let bounds = $0[kCGWindowBounds as String] as? [String: Double] else { return false }
        return bounds["Width"]! > 230 && bounds["Height"]! > 170
    }.max { a, b in
        let am = a[kCGWindowBounds as String] as! [String: Double]
        let bm = b[kCGWindowBounds as String] as! [String: Double]
        return am["Width"]! * am["Height"]! < bm["Width"]! * bm["Height"]!
    }
    guard let biggest = largest else { exit(3) }
    output(["id": biggest[kCGWindowNumber as String]!, "hidden": app.isHidden,
            "active": app.isActive, "onscreen": biggest[kCGWindowIsOnscreen as String] as? Bool ?? false,
            "bounds": biggest[kCGWindowBounds as String]!,
            "display": ["width": CGDisplayBounds(CGMainDisplayID()).width,
                        "height": CGDisplayBounds(CGMainDisplayID()).height],
            "frontmost": NSWorkspace.shared.frontmostApplication?.localizedName ?? ""])
case "hide":
    output(["accepted": app.hide()])
case "show":
    _ = app.unhide()
    output(["accepted": app.activate(options: [.activateAllWindows])])
case "visibilityCycle":
    guard args.count >= 5, let target = UInt32(args[4]),
          ["hidden", "minimized"].contains(args[3]) else { exit(2) }
    func onscreen() -> Bool {
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                 kCGNullWindowID) as? [[String: Any]] ?? []
        return windows.contains { ($0[kCGWindowNumber as String] as? UInt32) == target }
    }
    func waitFor(_ seconds: Double, _ condition: () -> Bool) -> Bool {
        let deadline = Date().addingTimeInterval(seconds)
        while !condition() && Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.04))
        }
        return condition()
    }
    func postKey(_ code: CGKeyCode) {
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
            event?.flags = .maskCommand
            event?.postToPid(pid)
        }
    }
    func axBool(_ element: AXUIElement, _ name: String) -> Bool? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return value as? Bool
    }
    let ax = AXUIElementCreateApplication(pid)
    if args[3] == "hidden" {
        postKey(4) // Command-H follows the application's normal Hide menu item.
        if !waitFor(0.6, { app.isHidden }) {
            _ = AXUIElementSetAttributeValue(ax, kAXHiddenAttribute as CFString, kCFBooleanTrue)
        }
        if !waitFor(0.6, { app.isHidden }) {
            _ = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first?
                .activate(options: [.activateAllWindows])
            _ = app.hide()
        }
        let didHide = waitFor(0.65, { app.isHidden })
        if didHide { Thread.sleep(forTimeInterval: 3.15) }
        _ = AXUIElementSetAttributeValue(ax, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        _ = app.unhide()
        _ = app.activate(options: [.activateAllWindows])
        let visible = waitFor(1.5, { !app.isHidden && app.isActive })
        output(["accepted": didHide && visible, "observedHidden": didHide, "restored": visible])
    } else {
        guard args.count == 8, let x = Double(args[5]), let y = Double(args[6]) else { exit(2) }
        var value: CFTypeRef?
        let lookup = AXUIElementCopyAttributeValue(ax, kAXFocusedWindowAttribute as CFString, &value)
        let win = axElement(value)
        let button = win.flatMap { axElement(axValue($0, kAXMinimizeButtonAttribute)) }
        let point = CGPoint(x: x, y: y)
        let hit = hitAt(point)
        let wasVisible = onscreen() && !app.isHidden
        guard wasVisible else { output(["accepted": false, "initiallyOnscreen": false]); exit(0) }
        let before = desktopState(pid)
        var status: Int32? = nil
        switch args[7] {
        case "click": click(point)
        case "ax":
            if let button { status = AXUIElementPerformAction(button, kAXPressAction as CFString).rawValue }
        case "attribute":
            if let win {
                status = AXUIElementSetAttributeValue(win, kAXMinimizedAttribute as CFString, kCFBooleanTrue).rawValue
            }
        case "key": postKey(46) // Command-M
        default: exit(2)
        }
        let mini = waitFor(1.5) {
            !app.isHidden && (!onscreen() || win.flatMap { axBool($0, kAXMinimizedAttribute) } == true)
        }
        let axMinimized = win.flatMap { axBool($0, kAXMinimizedAttribute) }
        let disappeared = !onscreen()
        if mini { Thread.sleep(forTimeInterval: 3.15) }
        if let win {
            _ = AXUIElementSetAttributeValue(win, kAXMinimizedAttribute as CFString, kCFBooleanFalse)
        }
        _ = app.activate(options: [.activateAllWindows])
        if !waitFor(0.4, { onscreen() }), let bundle = app.bundleURL {
            let config = NSWorkspace.OpenConfiguration()
            config.activates = true
            config.createsNewApplicationInstance = false
            NSWorkspace.shared.openApplication(at: bundle, configuration: config) { _, _ in }
        }
        let restored = waitFor(2) {
            onscreen() && !app.isHidden && app.isActive && win.flatMap { axBool($0, kAXMinimizedAttribute) } != true
        }
        output(["accepted": mini && restored, "observedMinimized": mini, "restored": restored,
                "windowID": target, "windowDisappeared": disappeared, "axWindowStatus": lookup.rawValue,
                "method": args[7], "hit": hit, "before": before,
                "button": button.map { axDescription($0) as Any } ?? NSNull(),
                "actionStatus": status.map { $0 as Any } ?? NSNull(),
                "axMinimized": axMinimized.map { $0 as Any } ?? NSNull()])
    }
case "ocr":
    guard args.count == 4 else { exit(2) }
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = false
    request.recognitionLanguages = ["en-US"]
    try VNImageRequestHandler(url: URL(fileURLWithPath: args[3])).perform([request])
    let labels: [[String: Any]] = (request.results ?? []).compactMap { match in
        guard let candidate = match.topCandidates(1).first else { return nil }
        let rect = match.boundingBox
        return ["text": candidate.string, "x": rect.midX, "y": 1 - rect.midY]
    }
    output(labels)
case "click", "dialogClick":
    guard args.count >= 5, let x = Double(args[3]), let y = Double(args[4]) else { exit(2) }
    guard args[1] == "dialogClick" || app.isActive else { exit(2) }
    let count = args.count == 6 && args[5] == "double" ? 2 : 1
    let hit = hitAt(CGPoint(x: x, y: y))
    click(CGPoint(x: x, y: y), count: count)
    output(["posted": true, "hit": hit])
case "key", "dialogKey":
    guard args.count == 5, let key = UInt16(args[3]), let flags = UInt64(args[4]) else { exit(2) }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: down) else { exit(4) }
        event.flags = CGEventFlags(rawValue: flags)
        if args[1] == "dialogKey" {
            event.post(tap: .cghidEventTap)
        } else {
            event.postToPid(pid)
        }
    }
    output(["posted": true])
case "dialogText":
    guard args.count == 4 else { exit(2) }
    let units = Array(args[3].utf16)
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down) else { exit(4) }
        units.withUnsafeBufferPointer {
            if let pointer = $0.baseAddress { event.keyboardSetUnicodeString(stringLength: $0.count, unicodeString: pointer) }
        }
        event.post(tap: .cghidEventTap)
    }
    output(["posted": true])
default:
    exit(2)
}
