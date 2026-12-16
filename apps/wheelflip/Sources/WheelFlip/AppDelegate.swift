import AppKit

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private enum Status {
        case running, off, needsPermission
    }

    private static let enabledKey = "enabled"

    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let menu = NSMenu()
    private let tap = ScrollTap()
    private var permissionTimer: Timer?

    private var wantsEnabled: Bool {
        get { UserDefaults.standard.object(forKey: Self.enabledKey) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: Self.enabledKey) }
    }

    private var status: Status {
        if !wantsEnabled { return .off }
        return tap.isRunning ? .running : .needsPermission
    }

    // MARK: - 실행

    func applicationDidFinishLaunching(_ notification: Notification) {
        // 두 개가 같이 돌면 두 번 반전되어 상쇄된다. 나중에 뜬 쪽이 끝낸다.
        if let id = Bundle.main.bundleIdentifier {
            let me = NSRunningApplication.current
            if NSRunningApplication.runningApplications(withBundleIdentifier: id).contains(where: { $0 != me }) {
                NSApp.terminate(nil)
                return
            }
        }

        menu.delegate = self
        menu.autoenablesItems = false
        statusItem.menu = menu

        if wantsEnabled, !Accessibility.isTrusted { Accessibility.prompt() }
        apply()

        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(didWake), name: NSWorkspace.didWakeNotification, object: nil)
    }

    @objc private func didWake() {
        tap.restoreIfNeeded()
        refreshIcon()
    }

    /// 저장된 켜짐 · 꺼짐 값과 권한 상태에 맞춰 탭을 맞춘다.
    private func apply() {
        permissionTimer?.invalidate()
        permissionTimer = nil

        if !wantsEnabled {
            tap.setEnabled(false)
        } else if Accessibility.isTrusted, tap.install() {
            tap.setEnabled(true)
        } else {
            // 권한이 허용되면 재실행 없이 바로 탭을 건다.
            let timer = Timer(timeInterval: 2, repeats: true) { [weak self] _ in
                guard let self, Accessibility.isTrusted else { return }
                self.apply()
            }
            RunLoop.main.add(timer, forMode: .common)
            permissionTimer = timer
        }
        refreshIcon()
    }

    private func refreshIcon() {
        guard let button = statusItem.button else { return }
        if button.image == nil {
            let image = NSImage(systemSymbolName: "computermouse", accessibilityDescription: "WheelFlip")
            image?.isTemplate = true
            button.image = image
            if image == nil { button.title = "휠" }
        }
        button.appearsDisabled = status != .running
        button.toolTip =
            switch status {
            case .running: "WheelFlip — 마우스 세로 스크롤 반전 중"
            case .off: "WheelFlip — 꺼짐"
            case .needsPermission: "WheelFlip — 손쉬운 사용 권한 필요"
            }
    }

    // MARK: - 메뉴

    func menuNeedsUpdate(_ menu: NSMenu) {
        tap.restoreIfNeeded()
        refreshIcon()
        menu.removeAllItems()

        let status = status
        let headline =
            switch status {
            case .running: "동작 중 — 마우스 세로 스크롤 반전"
            case .off: "꺼짐"
            case .needsPermission: "손쉬운 사용 권한이 필요합니다"
            }
        menu.addItem(info(headline))

        if status == .running {
            let counts = tap.counts
            menu.addItem(info("이번 실행: 마우스 반전 \(counts.mouse) · 트랙패드 통과 \(counts.trackpad)"))
        }
        if let other = Conflict.runningAppName {
            menu.addItem(info("⚠︎ \(other) 실행 중 — 반전이 겹칩니다"))
        }
        menu.addItem(.separator())

        let toggle = action("마우스 세로 스크롤 반전", #selector(toggleEnabled))
        toggle.state = wantsEnabled ? .on : .off
        menu.addItem(toggle)

        if status == .needsPermission {
            menu.addItem(action("손쉬운 사용 권한 허용…", #selector(requestPermission)))
        }
        menu.addItem(.separator())

        let login = action("로그인 시 실행", #selector(toggleLoginItem))
        login.state = LoginItem.isEnabled ? .on : .off
        menu.addItem(login)

        menu.addItem(.separator())
        let quit = action("종료", #selector(quit))
        quit.keyEquivalent = "q"
        menu.addItem(quit)
    }

    private func info(_ title: String) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        item.isEnabled = false
        return item
    }

    private func action(_ title: String, _ selector: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: selector, keyEquivalent: "")
        item.target = self
        return item
    }

    // MARK: - 동작

    @objc private func toggleEnabled() {
        wantsEnabled.toggle()
        if wantsEnabled, !Accessibility.isTrusted { Accessibility.prompt() }
        apply()
    }

    @objc private func requestPermission() {
        Accessibility.prompt()
        Accessibility.openSettings()
    }

    @objc private func toggleLoginItem() {
        do {
            try LoginItem.set(!LoginItem.isEnabled)
        } catch {
            let alert = NSAlert()
            alert.messageText = "로그인 항목을 바꾸지 못했습니다"
            alert.informativeText = error.localizedDescription
            NSApp.activate(ignoringOtherApps: true)
            alert.runModal()
        }
    }

    @objc private func quit() {
        tap.setEnabled(false)
        NSApp.terminate(nil)
    }
}
