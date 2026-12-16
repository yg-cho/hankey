import CoreGraphics

/// 스크롤 이벤트를 낸 장치 종류.
public enum ScrollSource: Equatable {
    /// 휠 마우스. 줄 단위(비연속) 이벤트를 낸다.
    case mouse
    /// 트랙패드(내장 · 블루투스). 픽셀 단위(연속) 이벤트를 낸다.
    case trackpad
}

public enum ScrollReversal {
    /// 연속 이벤트 여부로 출처를 가른다. 장치 이름이나 연결 방식은 보지 않는다.
    public static func source(isContinuous: Bool) -> ScrollSource {
        isContinuous ? .trackpad : .mouse
    }

    /// 스크롤 이벤트가 아니면 nil.
    public static func source(of event: CGEvent) -> ScrollSource? {
        guard event.type == .scrollWheel else { return nil }
        return source(isContinuous: event.getIntegerValueField(.scrollWheelEventIsContinuous) != 0)
    }

    /// 마우스 이벤트면 세로축 값의 부호를 뒤집는다. 가로축과 트랙패드 이벤트는 건드리지 않는다.
    /// - Returns: 판별한 출처. 스크롤 이벤트가 아니면 nil.
    @discardableResult
    public static func reverseVerticalIfMouse(_ event: CGEvent) -> ScrollSource? {
        guard let source = source(of: event) else { return nil }
        guard source == .mouse else { return source }

        let line = event.getIntegerValueField(.scrollWheelEventDeltaAxis1)
        let fixed = event.getDoubleValueField(.scrollWheelEventFixedPtDeltaAxis1)
        let point = event.getIntegerValueField(.scrollWheelEventPointDeltaAxis1)

        // 순서 고정: 줄 값을 쓰면 나머지 두 값이 다시 계산되므로 줄 값을 먼저 쓴다.
        event.setIntegerValueField(.scrollWheelEventDeltaAxis1, value: -line)
        event.setDoubleValueField(.scrollWheelEventFixedPtDeltaAxis1, value: -fixed)
        event.setIntegerValueField(.scrollWheelEventPointDeltaAxis1, value: -point)
        return source
    }
}
