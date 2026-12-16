import AppKit

// 진단용: 현재 상태만 출력하고 끝낸다. 아무것도 바꾸지 않는다.
if CommandLine.arguments.contains("--status") {
    print("손쉬운 사용 권한: \(Accessibility.isTrusted)")
    print("로그인 시 실행: \(LoginItem.isEnabled)")
    print("함께 실행 중인 반전 앱: \(Conflict.runningAppName ?? "없음")")
    exit(0)
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
