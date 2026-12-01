import AppKit
import CoreGraphics
import ApplicationServices

let args = CommandLine.arguments
guard args.count >= 3, let pid = Int32(args[1]),
      let app = NSRunningApplication(processIdentifier: pid) else { exit(1) }
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], 0) as? [[String: Any]] ?? []
guard windows.contains(where: { ($0[kCGWindowOwnerPID as String] as? Int32) == pid &&
                                ($0[kCGWindowLayer as String] as? Int) == 0 }) else { exit(1) }
if args[2] == "ready" { exit(0) }
let keys: [Character: CGKeyCode] = ["a":0,"s":1,"d":2,"f":3,"h":4,"g":5,"z":6,"x":7,"c":8,"v":9,
    "b":11,"q":12,"w":13,"e":14,"r":15,"y":16,"t":17,"-":27,"o":31,"u":32,"i":34,"p":35,"\n":36,
    "l":37,"j":38,"k":40,"n":45,"m":46," ":49,"↓":125]
func key(_ char: Character, _ flags: CGEventFlags = []) {
    guard let code = keys[char] else { exit(2) }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down) else { exit(3) }
        event.flags = flags
        event.postToPid(pid)
        usleep(24000)
    }
}
_ = app.activate(options: [])
switch args[2] {
case "close":
    let target = AXUIElementCreateApplication(pid)
    var list: CFTypeRef?
    guard AXUIElementCopyAttributeValue(target, kAXWindowsAttribute as CFString, &list) == .success,
          let owned = list as? [AXUIElement], let window = owned.first else { exit(4) }
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(window, kAXCloseButtonAttribute as CFString, &value) == .success,
          let button = value, CFGetTypeID(button) == AXUIElementGetTypeID(),
          AXUIElementPerformAction(button as! AXUIElement, kAXPressAction as CFString) == .success else { exit(5) }
case "enter": key("\n")
case "down": key("↓")
case "draft": for char in args[3] { key(char) }
case "type": for char in args[3] { key(char) }; key("\n")
default: exit(2)
}
