import CoreGraphics
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list {
    if let owner = w[kCGWindowOwnerName as String] as? String, owner.lowercased().contains("ovelo") {
        if let num = w[kCGWindowNumber as String] as? Int {
            let title = w[kCGWindowName as String] as? String ?? ""
            print("\(num)\t\(title)")
        }
    }
}
