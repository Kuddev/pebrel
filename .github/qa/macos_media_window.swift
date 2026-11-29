import AppKit
import CoreGraphics
import Foundation
import Vision

let args = CommandLine.arguments
func output(_ object: Any) {
    let bytes = try! JSONSerialization.data(withJSONObject: object)
    print(String(decoding: bytes, as: UTF8.self))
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
        guard args.count == 7, let x = Double(args[5]), let y = Double(args[6]) else { exit(2) }
        var value: CFTypeRef?
        let lookup = AXUIElementCopyAttributeValue(ax, kAXFocusedWindowAttribute as CFString, &value)
        let win: AXUIElement? = value.flatMap { CFGetTypeID($0) == AXUIElementGetTypeID() ?
                                                   ($0 as! AXUIElement) : nil }
        let wasVisible = onscreen() && !app.isHidden
        guard wasVisible else { output(["accepted": false, "initiallyOnscreen": false]); exit(0) }
        // Click the yellow button in the captured product window, then check
        // that the same WindowServer ID leaves the screen with the app unhidden.
        click(CGPoint(x: x, y: y))
        let mini = waitFor(1.5) { !onscreen() && !app.isHidden }
        let axMinimized = win.flatMap { axBool($0, kAXMinimizedAttribute) }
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
        let restored = waitFor(2) { onscreen() && !app.isHidden && app.isActive }
        output(["accepted": mini && restored, "observedMinimized": mini, "restored": restored,
                "windowID": target, "axWindowStatus": lookup.rawValue,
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
    click(CGPoint(x: x, y: y), count: count)
    output(["posted": true])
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
default:
    exit(2)
}
