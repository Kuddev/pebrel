import AppKit
import CoreGraphics
import Foundation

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
    let windows = relevant.compactMap { entry -> (Int, Int)? in
        guard let bounds = entry[kCGWindowBounds as String] as? [String: Double],
              let width = bounds["Width"], let height = bounds["Height"],
              width > 200, height > 150,
              let id = entry[kCGWindowNumber as String] as? Int else { return nil }
        return (id, Int(width * height))
    }
    guard let biggest = windows.max(by: { $0.1 < $1.1 }) else { exit(3) }
    output(["id": biggest.0, "hidden": app.isHidden, "active": app.isActive])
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
