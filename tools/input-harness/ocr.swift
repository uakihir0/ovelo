import Vision
import AppKit
import Foundation

// ocr.swift — recognize text in a PNG and print observations as
// "text\tx0\ty0\tx1\ty1" in pixel coordinates (top-left origin).
let args = CommandLine.arguments
guard args.count > 1, let img = NSImage(contentsOfFile: args[1]),
      let tiff = img.tiffRepresentation,
      let bmp = NSBitmapImageRep(data: tiff),
      let cg = bmp.cgImage else {
    print("ERROR: cannot load image"); exit(2)
}
let req = VNRecognizeTextRequest()
req.recognitionLevel = .accurate
req.usesLanguageCorrection = false
let handler = VNImageRequestHandler(cgImage: cg, options: [:])
try? handler.perform([req])
let H = CGFloat(cg.height)
let W = CGFloat(cg.width)
for obs in req.results ?? [] {
    guard let cand = obs.topCandidates(1).first else { continue }
    let box = obs.boundingBox
    let x0 = box.origin.x * W
    let y0 = (1 - box.origin.y - box.size.height) * H
    let x1 = (box.origin.x + box.size.width) * W
    let y1 = (1 - box.origin.y) * H
    print("\(cand.string)\t\(Int(x0))\t\(Int(y0))\t\(Int(x1))\t\(Int(y1))")
}
