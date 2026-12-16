// Test helper for verify-bar.sh and measure-bar.sh, kept out of the salpi-bar binary.
// Reads and presses only the status item of the salpi-bar process named by <bar-pid>.
//
//   bar-ax title <bar-pid>         status item title
//   bar-ax open <bar-pid>          open the menu, wait until it shows
//   bar-ax close <bar-pid>         close the menu if it is open, wait until it hides
//   bar-ax is-open <bar-pid>       exit 0 when the menu is showing
//   bar-ax rows <bar-pid>          one line per top-level menu item, tab separated:
//                                  summary|section|item <title>, or
//                                  proc <section> <pid> <title> <name in its submenu>;
//                                  the summary panel gives one summary line per line of
//                                  each section's accessibility text
//   bar-ax menu-frame <bar-pid>    x,y,w,h of the open menu, for screencapture -R
//   bar-ax tree <bar-pid>          every item title, indented by submenu depth
//   bar-ax press <bar-pid> <owned-pid> <section> <title> [<confirm-title>]
//                                  press the item <title> under a process row of
//                                  <section>, or its <confirm-title> child; refuses
//                                  unless the pressed title names (<owned-pid>)
//   bar-ax styles <bar-pid>        items of the open menu's 메뉴바 표시 submenu: <mark> <title>
//   bar-ax style <bar-pid> <title> press <title> in the open menu's 메뉴바 표시 submenu
//   bar-ax quit <bar-pid>          press the top-level 종료 item of the open menu
//   bar-ax windows <bar-pid>       number of windows salpi-bar has
//   bar-ax cpu <pid>               CPU time (user + system) of <pid>, µs
import AppKit
import ApplicationServices

let sections = ["CPU 상위", "메모리 상위", "일시 정지됨"]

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

func title(_ el: AXUIElement) -> String {
    (attr(el, kAXTitleAttribute) as? String ?? "").replacingOccurrences(of: "\t", with: " ")
}

/// Text of the static text elements below `el`, as the summary panel exposes its sections.
func panelTexts(_ el: AXUIElement, _ depth: Int = 0) -> [String] {
    if attr(el, kAXRoleAttribute) as? String == kAXStaticTextRole as String {
        let text = (attr(el, kAXDescriptionAttribute) as? String) ?? (attr(el, kAXValueAttribute) as? String)
        return text.map { [$0] } ?? []
    }
    guard depth < 3 else { return [] }
    return kids(el).flatMap { panelTexts($0, depth + 1) }
}

func pid(of el: AXUIElement) -> pid_t {
    var owner: pid_t = 0
    return AXUIElementGetPid(el, &owner) == .success ? owner : -1
}

/// Presses `el` only when it belongs to the salpi-bar process this run was given.
func pressOwned(_ el: AXUIElement, _ barPid: String) {
    guard String(pid(of: el)) == barPid else {
        fail("refusing to press an item of pid \(pid(of: el)), not salpi-bar \(barPid)", 3)
    }
    pressDetached(el)
}

func submenuItems(_ el: AXUIElement) -> [AXUIElement] { kids(el).first.map(kids) ?? [] }

func ownedPid(in title: String) -> String? {
    guard let open = title.lastIndex(of: "("), let close = title.lastIndex(of: ")"), open < close
    else { return nil }
    let digits = title[title.index(after: open)..<close]
    return digits.allSatisfy(\.isNumber) && !digits.isEmpty ? String(digits) : nil
}

func targetName(_ actionTitle: String) -> String {
    guard let dot = actionTitle.range(of: " · "), let paren = actionTitle.range(of: " (", options: .backwards)
    else { return "" }
    return String(actionTitle[dot.upperBound..<paren.lowerBound])
}

func barApp(_ pidText: String) -> AXUIElement {
    guard let pid = Int32(pidText) else { fail("not a pid: \(pidText)") }
    guard NSRunningApplication(processIdentifier: pid)?.executableURL?.lastPathComponent == "salpi-bar"
    else { fail("pid \(pid) is not salpi-bar") }
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 3.0)
    return app
}

func barItem(_ pidText: String) -> AXUIElement {
    guard let bar = attr(barApp(pidText), "AXExtrasMenuBar"), CFGetTypeID(bar) == AXUIElementGetTypeID(),
        let item = kids(bar as! AXUIElement).first
    else { fail("salpi-bar \(pidText) has no status item") }
    return item
}

func styleItems(_ item: AXUIElement) -> [AXUIElement] {
    guard isOpen(item) else { fail("menu is not open", 1) }
    guard let row = submenuItems(item).first(where: { title($0) == "메뉴바 표시" }) else {
        fail("no 메뉴바 표시 item", 1)
    }
    return submenuItems(row)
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

let args = CommandLine.arguments
guard args.count >= 3 else { fail("usage: see the header of bar-ax.swift") }

switch args[1] {
case "title":
    print(title(barItem(args[2])))

case "open":
    let item = barItem(args[2])
    if !isOpen(item) { pressOwned(item, args[2]) }
    guard waitFor(3.0, { isOpen(item) }) else { fail("menu did not open", 1) }

case "close":
    let item = barItem(args[2])
    if isOpen(item), let menu = kids(item).first {
        _ = AXUIElementPerformAction(menu, kAXCancelAction as CFString)
    }
    guard waitFor(3.0, { !isOpen(item) }) else { fail("menu did not close", 1) }

case "is-open":
    exit(isOpen(barItem(args[2])) ? 0 : 1)

case "rows":
    let item = barItem(args[2])
    var section = ""
    for row in submenuItems(item) {
        let text = title(row)
        let panel = text.isEmpty ? panelTexts(row) : []
        if !panel.isEmpty {
            for line in panel.flatMap({ $0.split(separator: "\n") }) { print("summary\t\(line)") }
        } else if sections.contains(text) {
            section = text
            print("section\t\(text)")
        } else if let first = submenuItems(row).first, let pid = ownedPid(in: title(first)) {
            print("proc\t\(section)\t\(pid)\t\(text)\t\(targetName(title(first)))")
        } else if (attr(row, kAXEnabledAttribute) as? Bool) == false {
            print("summary\t\(text)")
        } else {
            print("item\t\(text)")
        }
    }

case "tree":
    func walk(_ el: AXUIElement, _ depth: Int) {
        for row in submenuItems(el) {
            print(String(repeating: "\t", count: depth) + title(row))
            walk(row, depth + 1)
        }
    }
    walk(barItem(args[2]), 0)

case "press":
    guard args.count == 6 || args.count == 7 else {
        fail("usage: bar-ax press <bar-pid> <owned-pid> <section> <title> [<confirm-title>]")
    }
    let item = barItem(args[2])
    guard isOpen(item) else { fail("menu is not open", 1) }
    let (owned, section, wanted) = (args[3], args[4], args[5])
    var inSection = false
    var found: AXUIElement?
    for row in submenuItems(item) where found == nil {
        let text = title(row)
        if sections.contains(text) {
            inSection = text == section
        } else if inSection {
            found = submenuItems(row).first { title($0) == wanted }
        }
    }
    if args.count == 7, let parent = found {
        found = submenuItems(parent).first { title($0) == args[6] }
    }
    guard let target = found else { fail("no item '\(args.last!)' under \(section)", 1) }
    let pressed = title(target)
    guard ownedPid(in: pressed) == owned else { fail("refusing to press '\(pressed)'", 3) }
    print(pressed)
    pressOwned(target, args[2])
    usleep(300_000)

case "styles":
    for style in styleItems(barItem(args[2])) {
        print("\(attr(style, kAXMenuItemMarkCharAttribute) as? String ?? "")\t\(title(style))")
    }

case "style":
    guard args.count == 4 else { fail("usage: bar-ax style <bar-pid> <title>") }
    guard let style = styleItems(barItem(args[2])).first(where: { title($0) == args[3] }) else {
        fail("no style '\(args[3])'", 1)
    }
    pressOwned(style, args[2])
    usleep(300_000)

case "quit":
    let item = barItem(args[2])
    guard isOpen(item) else { fail("menu is not open", 1) }
    guard let quit = submenuItems(item).first(where: { title($0) == "종료" }) else {
        fail("no 종료 item", 1)
    }
    pressOwned(quit, args[2])
    usleep(300_000)

case "menu-frame":
    let item = barItem(args[2])
    guard isOpen(item), let menu = kids(item).first,
        let p = attr(menu, kAXPositionAttribute), let s = attr(menu, kAXSizeAttribute)
    else { fail("menu is not open", 1) }
    var origin = CGPoint.zero, size = CGSize.zero
    AXValueGetValue(p as! AXValue, .cgPoint, &origin)
    AXValueGetValue(s as! AXValue, .cgSize, &size)
    print("\(Int(origin.x)),\(Int(origin.y)),\(Int(size.width)),\(Int(size.height))")

case "windows":
    print((attr(barApp(args[2]), kAXWindowsAttribute) as? [AXUIElement])?.count ?? 0)

case "cpu":
    guard let pid = Int32(args[2]) else { fail("not a pid: \(args[2])") }
    var info = rusage_info_v4()
    let status = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) {
            proc_pid_rusage(pid, RUSAGE_INFO_V4, $0)
        }
    }
    guard status == 0 else { fail("proc_pid_rusage failed for \(pid)") }
    // The rusage CPU times count mach absolute time units, not nanoseconds.
    var timebase = mach_timebase_info_data_t()
    mach_timebase_info(&timebase)
    let ticks = info.ri_user_time + info.ri_system_time
    print(ticks * UInt64(timebase.numer) / UInt64(timebase.denom) / 1000)

default:
    fail("unknown command \(args[1])")
}
