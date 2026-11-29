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
case "minimize", "restore":
    let element = AXUIElementCreateApplication(pid)
    var result: CFTypeRef?
    let access = AXUIElementCopyAttributeValue(element, kAXWindowsAttribute as CFString, &result)
    guard access == .success, let windows = result as? [AXUIElement], let window = windows.first else {
        output(["accepted": false, "readError": access.rawValue]); exit(0)
    }
    let change = AXUIElementSetAttributeValue(window, kAXMinimizedAttribute as CFString,
                         (args[1] == "minimize") ? kCFBooleanTrue : kCFBooleanFalse)
    output(["accepted": change == .success, "writeError": change.rawValue])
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
        event.post(tap: .cghidEventTap)
        usleep(30000)
    }
    output(["posted": true])
case "key":
    guard args.count == 5, let key = UInt16(args[3]), let flags = UInt64(args[4]) else { exit(2) }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: down) else { exit(4) }
        event.flags = CGEventFlags(rawValue: flags)
        event.postToPid(pid)
    }
    output(["posted": true])
default:
    exit(2)
}
