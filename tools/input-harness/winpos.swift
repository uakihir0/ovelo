import CoreGraphics
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list {
    if let owner = w[kCGWindowOwnerName as String] as? String, owner.lowercased().contains("ovelo") {
        if let b = w[kCGWindowBounds as String] as? [String: CGFloat], let num = w[kCGWindowNumber as String] as? Int {
            print("\(num) \(b["X"]!) \(b["Y"]!) \(b["Width"]!) \(b["Height"]!)")
        }
    }
}
