import AppKit
import ApplicationServices
import ServiceManagement

/// 손쉬운 사용 권한. 이벤트를 고치는 탭을 걸려면 필요하다.
enum Accessibility {
    static var isTrusted: Bool { AXIsProcessTrusted() }

    /// 시스템 권한 요청 창을 띄운다(이미 한 번 물었으면 시스템이 다시 띄우지 않는다).
    static func prompt() {
        _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary)
    }

    static func openSettings() {
        let url = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        if let url = URL(string: url) { NSWorkspace.shared.open(url) }
    }
}

enum LoginItem {
    static var isEnabled: Bool { SMAppService.mainApp.status == .enabled }

    static func set(_ on: Bool) throws {
        if on {
            try SMAppService.mainApp.register()
        } else {
            try SMAppService.mainApp.unregister()
        }
    }
}

/// 같은 일을 하는 다른 앱. 함께 켜면 두 번 반전되어 상쇄된다.
enum Conflict {
    private static let bundleIDs = ["com.pilotmoon.scroll-reverser"]

    static var runningAppName: String? {
        for id in bundleIDs {
            if let app = NSRunningApplication.runningApplications(withBundleIdentifier: id).first {
                return app.localizedName ?? id
            }
        }
        return nil
    }
}
