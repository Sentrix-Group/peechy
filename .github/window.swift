// Clicks and types in the demo on a Mac. Leaves a context menu open.
// With `gallery` after the number of the process it uses the frame of the
// system, and with `minimise` it looks whether a spinner rests out of view.
import AppKit

guard CommandLine.arguments.count > 1, let pid = Int(CommandLine.arguments[1]) else {
    fatalError("needs the number of the process")
}
guard CGPreflightPostEventAccess() else {
    print("skipped: this terminal may not click and type")
    exit(0)
}

func check(_ ok: Bool, _ what: String) {
    print(ok ? "ok: \(what)" : "failed: \(what)")
    if !ok { exit(1) }
}

func place() -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    for w in all where w[kCGWindowOwnerPID as String] as? Int == pid {
        if let b = w[kCGWindowBounds as String] as? NSDictionary,
            let r = CGRect(dictionaryRepresentation: b), r.width > 300 {
            return r
        }
    }
    return nil
}

guard let window = place() else {
    check(false, "the window is on the screen")
    exit(1)
}
print("place \(window)")

// On the screen. The system only knows a double click by its count.
func post(_ type: CGEventType, _ at: CGPoint, _ button: CGMouseButton, count: Int64, wait: UInt32) {
    let e = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)
    e?.setIntegerValueField(.mouseEventClickState, value: count)
    e?.post(tap: .cghidEventTap)
    usleep(wait)
}

// In the window.
func mouse(
    _ type: CGEventType, _ x: CGFloat, _ y: CGFloat, _ button: CGMouseButton = .left, count: Int64 = 1,
    wait: UInt32 = 120_000
) {
    let now = place() ?? window
    post(type, CGPoint(x: now.minX + x, y: now.minY + y), button, count: count, wait: wait)
}

func click(_ x: CGFloat, _ y: CGFloat) {
    mouse(.mouseMoved, x, y)
    mouse(.leftMouseDown, x, y)
    mouse(.leftMouseUp, x, y)
}

// Keys by their place on a US keyboard.
let keys: [Character: CGKeyCode] = ["a": 0, "s": 1, "d": 2, "c": 8, "t": 17, "u": 32, "\n": 36]

func type(_ text: String, _ flags: CGEventFlags = []) {
    for c in text {
        for down in [true, false] {
            let e = CGEvent(keyboardEventSource: nil, virtualKey: keys[c]!, keyDown: down)
            e?.flags = flags
            e?.post(tap: .cghidEventTap)
            usleep(40_000)
        }
    }
}

func shoot(_ name: String) {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    p.arguments = ["-x", "shots/\(name).png"]
    do {
        try p.run()
        p.waitUntilExit()
    } catch {
        print("no picture \(name)")
    }
}

// The widths of the window for two seconds, without repeats.
func widths() -> [CGFloat] {
    var all: [CGFloat] = []
    for _ in 1...40 {
        if let w = place()?.width, w != all.last { all.append(w) }
        usleep(50_000)
    }
    return all
}

// The seconds of CPU so far.
func cpu() -> Double {
    let p = Process()
    let out = Pipe()
    p.executableURL = URL(fileURLWithPath: "/bin/ps")
    p.arguments = ["-o", "time=", "-p", "\(pid)"]
    p.standardOutput = out
    do { try p.run() } catch { return 0 }
    let data = out.fileHandleForReading.readDataToEndOfFile()
    let text = (String(data: data, encoding: .utf8) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    return text.split(separator: ":").reduce(0.0) { $0 * 60 + (Double($1) ?? 0) }
}

// These go on after a failure, so that one run tells everything.
var bad = false
func look(_ ok: Bool, _ what: String) {
    print(ok ? "ok: \(what)" : "failed: \(what)")
    if !ok { bad = true }
}

let mode = CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : ""
if mode == "gallery" {
    // An empty place.
    click(600, 600)
    usleep(500_000)
    // The system shows signs in its buttons when the pointer is there.
    mouse(.mouseMoved, 35, 14)
    shoot("gallery-frame")

    let before = place() ?? window
    let from = CGPoint(x: before.minX + 400, y: before.minY + 14)
    post(.mouseMoved, from, .left, count: 1, wait: 120_000)
    post(.leftMouseDown, from, .left, count: 1, wait: 120_000)
    for i in 1...12 {
        let to = CGPoint(x: from.x + CGFloat(5 * i), y: from.y + CGFloat(2 * i))
        post(.leftMouseDragged, to, .left, count: 1, wait: 40_000)
    }
    post(.leftMouseUp, CGPoint(x: from.x + 60, y: from.y + 24), .left, count: 1, wait: 500_000)
    let after = place() ?? window
    let (dx, dy) = (after.minX - before.minX, after.minY - before.minY)
    print("dragged by 60 24, moved by \(dx) \(dy)")
    look(dx > 40 && dx < 80 && dy > 10 && dy < 40, "dragging by the title bar")
    shoot("gallery-dragged")

    // Larger and never smaller on the way. Twice would bring it back.
    for (name, larger) in [("makes it large", true), ("brings it back", false)] {
        usleep(700_000)
        mouse(.mouseMoved, 500, 14)
        let old = place()?.width ?? 0
        for n in 1...2 {
            mouse(.leftMouseDown, 500, 14, count: Int64(n), wait: 30_000)
            mouse(.leftMouseUp, 500, 14, count: Int64(n), wait: 30_000)
        }
        let all = [old] + widths()
        print("widths \(all)")
        let once = zip(all, all.dropFirst()).allSatisfy { larger ? $0 <= $1 : $0 >= $1 }
        let new = all.last ?? old
        look(larger ? new > old : new < old, "a double click \(name)")
        if all.count > 1 { look(once, "and only once") } else { print("not reached: and only once") }
        shoot(larger ? "gallery-zoomed" : "gallery-back")
    }

    usleep(700_000)
    click(16, 14)
    sleep(1)
    look(place() == nil, "the close button closes")
    exit(bad ? 1 : 0)
}
if mode == "minimise" {
    click(600, 600)
    usleep(500_000)
    // "Look for new ones" shows a spinner for three seconds.
    click(490, 423)
    shoot("spinner")
    var start = cpu()
    sleep(2)
    let shown = cpu() - start
    sleep(3)
    click(490, 423)
    click(35, 14)
    usleep(700_000)
    look(place() == nil, "the middle button minimises")
    start = cpu()
    sleep(2)
    let away = cpu() - start
    print("a spinner for 2 s: \(shown) s of CPU in view, \(away) s minimised")
    look(away <= max(0.03, shown / 2), "a minimised window does not draw")
    exit(bad ? 1 : 0)
}

// The first click on a Mac only makes the window active.
click(400, 76)
usleep(500_000)
click(230, 22)
click(300, 190)
type("a", .maskCommand)
type("satu\ndua")
type("ac", .maskCommand)
sleep(1)
let copied = NSPasteboard.general.string(forType: .string)
check(copied == "satu\ndua", "typing two lines and copying, got \(copied ?? "nothing")")

// Twice on the title bar makes it large.
func double(_ x: CGFloat, _ y: CGFloat) {
    mouse(.mouseMoved, x, y)
    for n in 1...2 {
        mouse(.leftMouseDown, x, y, count: Int64(n), wait: 40_000)
        mouse(.leftMouseUp, x, y, count: Int64(n), wait: 40_000)
    }
    sleep(1)
}
double(150, 20)
let large = place()?.width ?? 0
check(large > window.width, "a double click makes it large, \(large) wide")

mouse(.mouseMoved, 300, 434)
mouse(.rightMouseDown, 300, 434, .right)
mouse(.rightMouseUp, 300, 434, .right)
