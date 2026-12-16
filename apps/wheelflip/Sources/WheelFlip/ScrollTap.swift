import CoreGraphics
import Foundation
import WheelFlipCore
import os

/// 스크롤 이벤트 탭. 전용 스레드의 런루프에서 돌기 때문에 메뉴를 열고 있어도 스크롤이 밀리지 않는다.
final class ScrollTap: @unchecked Sendable {
    struct Counts {
        var mouse = 0
        var trackpad = 0
    }

    private struct State {
        var wantsEnabled = false
        var counts = Counts()
    }

    private struct Box<T>: @unchecked Sendable { let value: T }

    private let state = OSAllocatedUnfairLock(initialState: State())
    private var port: CFMachPort?

    var isInstalled: Bool { port != nil }

    /// 탭이 실제로 켜져 있는지.
    var isRunning: Bool { port.map { CGEvent.tapIsEnabled(tap: $0) } ?? false }

    /// 이번 실행에서 반전한 마우스 이벤트 수와 그대로 보낸 트랙패드 이벤트 수.
    var counts: Counts { state.withLock { $0.counts } }

    /// 탭을 건다. 손쉬운 사용 권한이 없으면 false. 메인 스레드에서만 부른다.
    func install() -> Bool {
        if port != nil { return true }
        let mask = CGEventMask(1) << CGEventMask(CGEventType.scrollWheel.rawValue)
        guard let port = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .defaultTap,
            eventsOfInterest: mask, callback: scrollTapCallback,
            userInfo: Unmanaged.passUnretained(self).toOpaque())
        else { return false }
        self.port = port
        CGEvent.tapEnable(tap: port, enable: false)

        let source = Box(value: CFMachPortCreateRunLoopSource(kCFAllocatorDefault, port, 0))
        let thread = Thread {
            CFRunLoopAddSource(CFRunLoopGetCurrent(), source.value, .commonModes)
            CFRunLoopRun()
        }
        thread.name = "WheelFlip.ScrollTap"
        thread.qualityOfService = .userInteractive
        thread.start()
        return true
    }

    func setEnabled(_ on: Bool) {
        state.withLock { $0.wantsEnabled = on }
        if let port { CGEvent.tapEnable(tap: port, enable: on) }
    }

    /// 시스템이 탭을 끊었을 때(응답 지연 등) 다시 켠다. 사용자가 끈 상태면 그대로 둔다.
    func restoreIfNeeded() {
        guard let port, state.withLock({ $0.wantsEnabled }) else { return }
        if !CGEvent.tapIsEnabled(tap: port) { CGEvent.tapEnable(tap: port, enable: true) }
    }

    fileprivate func handle(_ type: CGEventType, _ event: CGEvent) {
        switch type {
        case .tapDisabledByTimeout, .tapDisabledByUserInput:
            restoreIfNeeded()
        case .scrollWheel:
            switch ScrollReversal.reverseVerticalIfMouse(event) {
            case .mouse: state.withLock { $0.counts.mouse += 1 }
            case .trackpad: state.withLock { $0.counts.trackpad += 1 }
            case nil: break
            }
        default:
            break
        }
    }
}

private func scrollTapCallback(
    proxy: CGEventTapProxy, type: CGEventType, event: CGEvent, refcon: UnsafeMutableRawPointer?
) -> Unmanaged<CGEvent>? {
    if let refcon {
        Unmanaged<ScrollTap>.fromOpaque(refcon).takeUnretainedValue().handle(type, event)
    }
    return Unmanaged.passUnretained(event)
}
