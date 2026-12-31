// Clicks and types in the demo on a Mac. Leaves a context menu open.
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

func mouse(_ type: CGEventType, _ x: CGFloat, _ y: CGFloat, _ button: CGMouseButton = .left, wait: UInt32 = 120_000) {
    let now = place() ?? window
    let at = CGPoint(x: now.minX + x, y: now.minY + y)
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)?
        .post(tap: .cghidEventTap)
    usleep(wait)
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
    for _ in 1...2 {
        mouse(.leftMouseDown, x, y, wait: 40_000)
        mouse(.leftMouseUp, x, y, wait: 40_000)
    }
    sleep(1)
}
double(150, 20)
let large = place()?.width ?? 0
check(large > window.width, "a double click makes it large, \(large) wide")

mouse(.mouseMoved, 300, 434)
mouse(.rightMouseDown, 300, 434, .right)
mouse(.rightMouseUp, 300, 434, .right)
