// Test helper for verify-real.sh, kept out of the jari binary. Reads and presses only the
// status item of the jari process named by <jari-pid>, and refuses an installed copy.
//
//   bar-ax title <jari-pid>          status item title; exits 1 when there is none
//   bar-ax open <jari-pid>           open the menu, wait until it shows
//   bar-ax close <jari-pid>          close the menu if it is open, wait until it hides
//   bar-ax rows <jari-pid>           one line per item of the open menu, tab separated:
//                                    <title> <shortcut in jari's form, empty when none>
//                                    <enabled 1|0>; a separator prints as "-"
//   bar-ax press <jari-pid> <title>  press the item <title> of the open menu
import AppKit
import ApplicationServices

func fail(_ message: String, _ code: Int32 = 2) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(code)
}

func attr(_ el: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    return AXUIElementCopyAttributeValue(el, name as CFString, &value) == .success ? value : nil
}

func kids(_ el: AXUIElement) -> [AXUIElement] {
    (attr(el, kAXChildrenAttribute) as? [AXUIElement]) ?? []
}

func title(_ el: AXUIElement) -> String { attr(el, kAXTitleAttribute) as? String ?? "" }

func menuItems(_ el: AXUIElement) -> [AXUIElement] { kids(el).first.map(kids) ?? [] }

func jariApp(_ pidText: String) -> AXUIElement {
    guard let pid = Int32(pidText) else { fail("not a pid: \(pidText)") }
    var buffer = [CChar](repeating: 0, count: 4096)
    guard proc_pidpath(pid, &buffer, UInt32(buffer.count)) > 0 else { fail("no process \(pid)") }
    let path = String(cString: buffer)
    guard (path as NSString).lastPathComponent == "jari" else { fail("pid \(pid) is not jari") }
    guard !path.hasPrefix(NSHomeDirectory() + "/.local/") else { fail("refusing installed \(path)") }
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 3.0)
    return app
}

func statusItem(_ pidText: String) -> AXUIElement {
    guard let bar = attr(jariApp(pidText), "AXExtrasMenuBar"), CFGetTypeID(bar) == AXUIElementGetTypeID(),
        let item = kids(bar as! AXUIElement).first
    else { fail("jari \(pidText) has no status item", 1) }
    return item
}

func isOpen(_ item: AXUIElement) -> Bool { (attr(item, kAXSelectedAttribute) as? Bool) ?? false }

func waitFor(_ seconds: Double, _ done: () -> Bool) -> Bool {
    let deadline = Date().addingTimeInterval(seconds)
    while Date() < deadline {
        if done() { return true }
        usleep(50_000)
    }
    return done()
}

/// AXPress on a menu bar item returns only after its menu closes.
func pressDetached(_ el: AXUIElement) {
    Thread.detachNewThread { _ = AXUIElementPerformAction(el, kAXPressAction as CFString) }
}

func number(_ el: AXUIElement, _ name: String) -> Int? { (attr(el, name) as? NSNumber)?.intValue }

/// AppKit's function-key characters: arrows at U+F700, F1 at U+F704.
func keyName(_ char: String) -> String? {
    guard let scalar = char.unicodeScalars.first else { return nil }
    switch scalar.value {
    case 0xF700: return "up"
    case 0xF701: return "down"
    case 0xF702: return "left"
    case 0xF703: return "right"
    case 0xF704...0xF726: return "f\(scalar.value - 0xF703)"
    default: return char.lowercased()
    }
}

func shortcut(_ el: AXUIElement) -> String {
    guard let key = keyName(attr(el, kAXMenuItemCmdCharAttribute) as? String ?? "") else { return "" }
    // Carbon menu modifiers: shift 1, option 2, control 4, 8 means no command key.
    let mods = number(el, kAXMenuItemCmdModifiersAttribute) ?? 0
    var text = ""
    if mods & 4 != 0 { text += "ctrl+" }
    if mods & 2 != 0 { text += "alt+" }
    if mods & 1 != 0 { text += "shift+" }
    if mods & 8 == 0 { text += "cmd+" }
    return text + key
}

let args = CommandLine.arguments
guard args.count >= 3 else { fail("usage: see the header of bar-ax.swift") }

switch args[1] {
case "title":
    print(title(statusItem(args[2])))

case "open":
    let item = statusItem(args[2])
    if !isOpen(item) { pressDetached(item) }
    guard waitFor(3.0, { isOpen(item) }) else { fail("menu did not open", 1) }

case "close":
    let item = statusItem(args[2])
    if isOpen(item), let menu = kids(item).first {
        _ = AXUIElementPerformAction(menu, kAXCancelAction as CFString)
    }
    guard waitFor(3.0, { !isOpen(item) }) else { fail("menu did not close", 1) }

case "rows":
    let item = statusItem(args[2])
    guard isOpen(item) else { fail("menu is not open", 1) }
    for row in menuItems(item) {
        let text = title(row)
        let enabled = (attr(row, kAXEnabledAttribute) as? Bool) ?? false
        print(text.isEmpty ? "-" : "\(text)\t\(shortcut(row))\t\(enabled ? 1 : 0)")
    }

case "press":
    guard args.count == 4 else { fail("usage: bar-ax press <jari-pid> <title>") }
    let item = statusItem(args[2])
    guard isOpen(item) else { fail("menu is not open", 1) }
    guard let row = menuItems(item).first(where: { title($0) == args[3] }) else {
        fail("no item '\(args[3])'", 1)
    }
    pressDetached(row)
    usleep(300_000)

default:
    fail("unknown command \(args[1])")
}
