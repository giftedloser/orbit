// Draws the DMG window background (660×400 pt) at 1x and 2x.
//   swift apps/orbit/packaging/macos/dmg-background.swift <out-dir>
// make-dmg.sh merges the two into one HiDPI TIFF. The result is committed,
// so this only needs re-running when the design changes.

import AppKit
import CoreText

let args = CommandLine.arguments
let out = URL(fileURLWithPath: args.count > 1 ? args[1] : ".")
let root = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
for f in ["GeistSerif-Regular.ttf", "Geist-Regular.ttf", "Geist-Medium.ttf"] {
    CTFontManagerRegisterFontsForURL(
        root.appendingPathComponent("kit/assets/fonts/\(f)") as CFURL, .process, nil)
}

func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

let W: CGFloat = 660, H: CGFloat = 400
// Icon centres, matching make-dmg.sh (Finder measures from the top).
let appX: CGFloat = 180, appsX: CGFloat = 480, iconY: CGFloat = 196

func draw(scale: CGFloat, to url: URL) {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(W * scale), pixelsHigh: Int(H * scale),
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: W, height: H)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let flip = { (y: CGFloat) in H - y }

    // Warm paper.
    rgb(0xf5f3ef).setFill()
    NSRect(x: 0, y: 0, width: W, height: H).fill()

    // Title in the display face, centred above the icons.
    let para = NSMutableParagraphStyle()
    para.alignment = .center
    let title = NSAttributedString(
        string: "Orbit",
        attributes: [
            .font: NSFont(name: "GeistSerif-Regular", size: 26) ?? NSFont.systemFont(ofSize: 26),
            .foregroundColor: rgb(0x1c1e20),
            .paragraphStyle: para,
        ])
    title.draw(in: NSRect(x: 0, y: flip(74), width: W, height: 34))

    // Arrow between the two icons: copper, hairline-weight, open chevron.
    let copper = rgb(0xc8763e)
    let y = flip(iconY)
    let line = NSBezierPath()
    line.move(to: NSPoint(x: appX + 78, y: y))
    line.line(to: NSPoint(x: appsX - 82, y: y))
    line.lineWidth = 1.75
    line.lineCapStyle = .round
    copper.setStroke()
    line.stroke()
    let head = NSBezierPath()
    head.move(to: NSPoint(x: appsX - 91, y: y + 7))
    head.line(to: NSPoint(x: appsX - 82, y: y))
    head.line(to: NSPoint(x: appsX - 91, y: y - 7))
    head.lineWidth = 1.75
    head.lineCapStyle = .round
    head.lineJoinStyle = .round
    head.stroke()

    // One quiet instruction at the foot.
    let hint = NSAttributedString(
        string: "Drag Orbit into Applications",
        attributes: [
            .font: NSFont(name: "Geist-Regular", size: 12) ?? NSFont.systemFont(ofSize: 12),
            .foregroundColor: rgb(0x6f7274),
            .paragraphStyle: para,
        ])
    hint.draw(in: NSRect(x: 0, y: flip(338), width: W, height: 18))

    NSGraphicsContext.restoreGraphicsState()
    try! rep.representation(using: .png, properties: [:])!.write(to: url)
}

draw(scale: 1, to: out.appendingPathComponent("background.png"))
draw(scale: 2, to: out.appendingPathComponent("background@2x.png"))
print("wrote background.png, background@2x.png")
