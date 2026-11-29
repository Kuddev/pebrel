import AppKit
import CoreGraphics
import Foundation
import Vision

let args = CommandLine.arguments
guard args.count >= 3, let pid = Int32(args[2]),
      let app = NSRunningApplication(processIdentifier: pid) else { exit(2) }
func output(_ object: Any) {
    let bytes = try! JSONSerialization.data(withJSONObject: object)
    print(String(decoding: bytes, as: UTF8.self))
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
    guard args.count == 4, ["hidden", "minimized"].contains(args[3]) else { exit(2) }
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
        var win: AXUIElement?
        let found = waitFor(1.0) {
            var result: CFTypeRef?
            _ = AXUIElementCopyAttributeValue(ax, kAXWindowsAttribute as CFString, &result)
            win = (result as? [AXUIElement])?.first
            return win != nil
        }
        guard found, let win = win else { output(["accepted": false, "gotWindow": false]); exit(0) }
        _ = AXUIElementSetAttributeValue(win, kAXMinimizedAttribute as CFString, kCFBooleanTrue)
        if !waitFor(0.5, { axBool(win, kAXMinimizedAttribute) == true }) { postKey(46) }
        let mini = waitFor(0.65, { axBool(win, kAXMinimizedAttribute) == true })
        if mini { Thread.sleep(forTimeInterval: 3.15) }
        _ = AXUIElementSetAttributeValue(win, kAXMinimizedAttribute as CFString, kCFBooleanFalse)
        _ = app.activate(options: [.activateAllWindows])
        let restored = waitFor(1.5, { axBool(win, kAXMinimizedAttribute) == false && app.isActive })
        output(["accepted": mini && restored, "observedMinimized": mini, "restored": restored])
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
case "click":
    guard args.count == 5, let x = Double(args[3]), let y = Double(args[4]), app.isActive else {
        exit(2)
    }
    let point = CGPoint(x: x, y: y)
    for type: CGEventType in [.mouseMoved, .leftMouseDown, .leftMouseUp] {
        guard let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point,
                                  mouseButton: .left) else { exit(4) }
        event.setIntegerValueField(.mouseEventClickState, value: 1)
        event.post(tap: .cghidEventTap)
        usleep(70000)
    }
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
