import AppKit
import CoreGraphics
import Foundation

let args = CommandLine.arguments
if args.count < 2 { exit(2) }
let path = URL(fileURLWithPath: args[1]).resolvingSymlinksInPath().standardizedFileURL.path
let apps = NSWorkspace.shared.runningApplications.filter {
    $0.bundleURL?.resolvingSymlinksInPath().standardizedFileURL.path == path
}
if args.count == 3 && args[2] == "terminate" {
    for app in apps { _ = app.terminate() }
}
let pids = Set(apps.map { $0.processIdentifier })
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    as? [[String: Any]] ?? []
let records: [[String: Any]] = windows.compactMap { window in
    guard let owner = window[kCGWindowOwnerPID as String] as? Int32,
          pids.contains(owner), (window[kCGWindowLayer as String] as? Int) == 0,
          let bounds = window[kCGWindowBounds as String] as? [String: Double],
          (bounds["Width"] ?? 0) > 300, (bounds["Height"] ?? 0) > 200 else { return nil }
    return ["pid": owner, "id": window[kCGWindowNumber as String]!, "bounds": bounds]
}
let result: [String: Any] = ["pids": Array(pids), "windows": records,
                           "screen": ["width": CGDisplayPixelsWide(CGMainDisplayID()),
                                      "height": CGDisplayPixelsHigh(CGMainDisplayID())]]
print(String(decoding: try! JSONSerialization.data(withJSONObject: result), as: UTF8.self))
