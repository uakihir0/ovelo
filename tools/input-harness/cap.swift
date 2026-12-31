import CoreGraphics
// optional argv[1]: owner pid — restrict matches to that process so a
// stale window from a previous probe/gate can never be captured in
// place of the app under test (z116: fossify's gate captured the k9
// window because list-head ordering is not app-aware).
let pidFilter: Int? = CommandLine.arguments.count > 1 ? Int(CommandLine.arguments[1]) : nil
// PID-filtered queries include offscreen windows: parallel probes
// overlap and macOS marks the occluded ones not-onscreen, but
// screencapture -l still renders their backing store correctly.
// Unfiltered discovery (interactive use) keeps the onscreen-only
// behavior so stale minimized windows never leak in.
let opts: CGWindowListOption = pidFilter != nil ? [.optionAll] : [.optionOnScreenOnly]
let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] ?? []
for w in list {
    if let owner = w[kCGWindowOwnerName as String] as? String, (owner.lowercased().contains("ovelo") || owner.lowercased().contains("oprobe")) {
        if let pid = pidFilter {
            guard let opid = w[kCGWindowOwnerPID as String] as? Int, opid == pid else { continue }
        }
        // Layer-0 windows only: the process also owns its menu bar
        // (layer 25) and status items, which screencapture then
        // faithfully captures as a 30px strip instead of the app.
        let layer = w[kCGWindowLayer as String] as? Int ?? -1
        if layer != 0 { continue }
        if let num = w[kCGWindowNumber as String] as? Int {
            let title = w[kCGWindowName as String] as? String ?? ""
            print("\(num)\t\(title)")
        }
    }
}
