// Test helper for verify-real.sh, kept out of the jari binary.
//
//   testwin window <seconds> <x> <y> <w> <h>   one plain resizable window, Cocoa
//                                               content rect, exits after <seconds>
//   testwin key <F-key code, decimal> [ctrl] [alt] [shift] [cmd]
//                                               posts one key press and release
import AppKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(2)
}

let args = CommandLine.arguments
switch args.count > 1 ? args[1] : "" {
case "window":
    let numbers = args.dropFirst(2).compactMap { Double($0) }
    guard args.count == 7, numbers.count == 5 else {
        fail("usage: testwin window <seconds> <x> <y> <w> <h>")
    }
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    let window = NSWindow(
        contentRect: NSRect(x: numbers[1], y: numbers[2], width: numbers[3], height: numbers[4]),
        styleMask: [.titled, .resizable],
        backing: .buffered,
        defer: false)
    window.title = "jari test window"
    window.minSize = NSSize(width: 100, height: 60)
    window.makeKeyAndOrderFront(nil)
    app.activate()
    DispatchQueue.main.asyncAfter(deadline: .now() + numbers[0]) { exit(0) }
    app.run()

case "key":
    guard args.count >= 3, let code = UInt16(args[2]) else {
        fail("usage: testwin key <F-key code, decimal> [ctrl] [alt] [shift] [cmd]")
    }
    // Physical function keys carry the fn flag, and a Carbon hotkey on one only fires
    // for events that have it.
    var flags: CGEventFlags = [.maskSecondaryFn]
    for name in args.dropFirst(3) {
        switch name {
        case "ctrl": flags.insert(.maskControl)
        case "alt": flags.insert(.maskAlternate)
        case "shift": flags.insert(.maskShift)
        case "cmd": flags.insert(.maskCommand)
        default: fail("unknown modifier \(name)")
        }
    }
    let source = CGEventSource(stateID: .hidSystemState)
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else {
            fail("cannot create key event")
        }
        event.flags = flags
        event.post(tap: .cghidEventTap)
        usleep(20_000)
    }

default:
    fail("usage: testwin window ... | testwin key ...")
}
