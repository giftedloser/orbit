// Video graphics for the Orbit demo: backdrop with window shadow, caption
// overlays, intro and outro cards. 1920×1080.
//   swift gfx.swift <out-dir> <orbit-repo>
import AppKit
import CoreText

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let repo = URL(fileURLWithPath: CommandLine.arguments[2])
for f in ["GeistSerif-Regular.ttf", "Geist-Regular.ttf", "Geist-Medium.ttf"] {
    CTFontManagerRegisterFontsForURL(
        repo.appendingPathComponent("kit/assets/fonts/\(f)") as CFURL, .process, nil)
}

let W: CGFloat = 1920, H: CGFloat = 1080
// Window placement (top-left origin), matching the compositor.
let winX: CGFloat = 240, winY: CGFloat = 196, winW: CGFloat = 1440, winH: CGFloat = 810

func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

func canvas(_ name: String, _ body: () -> Void) {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(W), pixelsHigh: Int(H),
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    body()
    NSGraphicsContext.restoreGraphicsState()
    try! rep.representation(using: .png, properties: [:])!
        .write(to: out.appendingPathComponent(name))
}

let flip = { (y: CGFloat) in H - y }

func backdrop() {
    rgb(0x0b0c0d).setFill()
    NSRect(x: 0, y: 0, width: W, height: H).fill()
    // A low copper glow from above, very quiet.
    let glow = NSGradient(colors: [rgb(0xc8763e, 0.16), rgb(0xc8763e, 0.05), rgb(0xc8763e, 0)],
                          atLocations: [0, 0.45, 1], colorSpace: .sRGB)!
    glow.draw(fromCenter: NSPoint(x: W / 2, y: flip(-160)), radius: 0,
              toCenter: NSPoint(x: W / 2, y: flip(-160)), radius: 1250, options: [])
    // Dither so the gradient never bands after H.264.
    var seed: UInt64 = 0x9e3779b97f4a7c15
    for y in stride(from: 0, to: Int(H), by: 1) {
        for x in stride(from: 0, to: Int(W), by: 1) {
            seed = seed &* 6364136223846793005 &+ 1442695040888963407
            let r = Int(seed >> 59)  // 0..31
            if r < 3 {
                (r == 0 ? NSColor(white: 1, alpha: 0.018) : NSColor(white: 0, alpha: 0.03)).setFill()
                NSRect(x: x, y: y, width: 1, height: 1).fill()
            }
        }
    }
}

func centered(_ s: String, font: String, size: CGFloat, color: NSColor, y: CGFloat,
              kern: CGFloat = 0) {
    let para = NSMutableParagraphStyle()
    para.alignment = .center
    let a = NSAttributedString(string: s, attributes: [
        .font: NSFont(name: font, size: size) ?? NSFont.systemFont(ofSize: size),
        .foregroundColor: color, .paragraphStyle: para, .kern: kern,
    ])
    let h = a.size().height
    a.draw(in: NSRect(x: 0, y: flip(y) - h / 2, width: W, height: h + 4))
}

// Backdrop with the window's shadow baked in.
canvas("bg.png") {
    backdrop()
    let r = NSRect(x: winX, y: flip(winY + winH), width: winW, height: winH)
    for (blur, off, a) in [(70.0, 34.0, 0.55), (18.0, 8.0, 0.35)] {
        NSGraphicsContext.saveGraphicsState()
        let sh = NSShadow()
        sh.shadowBlurRadius = blur
        sh.shadowOffset = NSSize(width: 0, height: -off)
        sh.shadowColor = NSColor(white: 0, alpha: a)
        sh.set()
        rgb(0x0b0c0d).setFill()
        NSBezierPath(roundedRect: r.insetBy(dx: 2, dy: 2), xRadius: 10, yRadius: 10).fill()
        NSGraphicsContext.restoreGraphicsState()
    }
    // Hairline rim so the dark window separates from the dark backdrop.
    rgb(0xffffff, 0.10).setStroke()
    let rim = NSBezierPath(roundedRect: r.insetBy(dx: -0.5, dy: -0.5), xRadius: 10.5, yRadius: 10.5)
    rim.lineWidth = 1
    rim.stroke()
}

let captions: [(String, String, String)] = [
    ("blocks", "Every command is a block", "Status, duration, jump between them, copy the output."),
    ("highlight", "Smart highlighting", "Status words, addresses and numbers pick up your theme\u{2019}s colours."),
    ("hints", "Hints", "Every link, path, address and hash gets a letter. Type it to open or copy."),
    ("fold", "Collapse any output", "One key turns a long session into a tidy list of what you ran."),
    ("splits", "Splits and broadcast", "Split again and again for a grid. Type once, run everywhere."),
    ("palette", "Command palette", "Every action, script, host and theme. \u{2318}P"),
    ("themes", "A picture behind every theme", "Ink wash, a night sky, embers, radio rings: each theme paints its own, in its own colours."),
    ("library", "Scripts library", "Saved commands with parameters. Fill in, preview, run."),
    ("hosts", "Hosts", "SSH, Mosh, Telnet and serial, passwords in the Keychain."),
    ("studio", "Shell Studio", "fzf, autosuggestions, prompts, history, set up with a click."),
    ("layout", "Make it yours", "Tabs on top or the side, pane headers, every button optional."),
    ("progress", "Progress you can see", "cargo, and anything else that reports progress, lights up the pane and its tab."),
    ("map", "The whole scrollback at a glance", "Rest on the edge: every command, failures in red. Drag to scrub."),
    ("git", "Paths and git, one click away", "The branch, what changed, and the pull request, from the status bar."),
    ("orbit", "orbit", "Everyday network commands, redrawn in your theme: ping as a live dot graph."),
    ("herdr", "herdr, built in", "Its server, sessions and agents, one click from the title bar."),
    ("brand", "The small things", "A glyph of its own, and a bell that ripples."),
    ("overview", "Overview", "Every tab, live, side by side. \u{2318}\u{21E7}\\"),
]
for (key, title, sub) in captions {
    canvas("cap-\(key).png") {
        centered(title, font: "GeistSerif-Regular", size: 38, color: rgb(0xeceae6), y: 92)
        centered(sub, font: "Geist-Regular", size: 18, color: rgb(0x8f949a), y: 142)
    }
}

let icon = NSImage(contentsOf: repo.appendingPathComponent("apps/orbit/assets/icon/icon-1024.png"))!
func card(_ name: String, _ sub: String) {
    canvas(name) {
        backdrop()
        let s: CGFloat = 132
        icon.draw(in: NSRect(x: W / 2 - s / 2, y: flip(372) - s / 2, width: s, height: s))
        centered("Orbit", font: "GeistSerif-Regular", size: 104, color: rgb(0xeceae6), y: 528)
        centered(sub, font: "Geist-Regular", size: 26, color: rgb(0x8f949a), y: 618)
    }
}
card("intro.png", "A fast, local-first terminal.")
card("outro.png", "Alpha, for macOS and Windows.")
print("ok")
