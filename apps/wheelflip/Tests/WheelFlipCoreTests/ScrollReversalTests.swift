import AppKit
import CoreGraphics
import XCTest

@testable import WheelFlipCore

final class ScrollReversalTests: XCTestCase {
    private struct Values: Equatable {
        var line1, point1, line2, point2: Int64
        var fixed1, fixed2: Double

        init(_ e: CGEvent) {
            line1 = e.getIntegerValueField(.scrollWheelEventDeltaAxis1)
            fixed1 = e.getDoubleValueField(.scrollWheelEventFixedPtDeltaAxis1)
            point1 = e.getIntegerValueField(.scrollWheelEventPointDeltaAxis1)
            line2 = e.getIntegerValueField(.scrollWheelEventDeltaAxis2)
            fixed2 = e.getDoubleValueField(.scrollWheelEventFixedPtDeltaAxis2)
            point2 = e.getIntegerValueField(.scrollWheelEventPointDeltaAxis2)
        }
    }

    /// 휠 마우스가 내는 것과 같은 줄 단위 이벤트.
    private func mouseEvent(vertical: Int32, horizontal: Int32 = 0) throws -> CGEvent {
        try XCTUnwrap(CGEvent(
            scrollWheelEvent2Source: nil, units: .line, wheelCount: 2,
            wheel1: vertical, wheel2: horizontal, wheel3: 0))
    }

    /// 트랙패드가 내는 것과 같은 픽셀 단위(연속) 이벤트.
    private func trackpadEvent(vertical: Int32, horizontal: Int32 = 0) throws -> CGEvent {
        let e = try XCTUnwrap(CGEvent(
            scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2,
            wheel1: vertical, wheel2: horizontal, wheel3: 0))
        e.setIntegerValueField(.scrollWheelEventScrollPhase, value: 2)  // changed
        return e
    }

    func testSourceRule() {
        XCTAssertEqual(ScrollReversal.source(isContinuous: false), .mouse)
        XCTAssertEqual(ScrollReversal.source(isContinuous: true), .trackpad)
    }

    func testLineEventIsMouseAndPixelEventIsTrackpad() throws {
        XCTAssertEqual(ScrollReversal.source(of: try mouseEvent(vertical: 3)), .mouse)
        XCTAssertEqual(ScrollReversal.source(of: try trackpadEvent(vertical: 30)), .trackpad)
    }

    func testMouseVerticalIsNegatedAndHorizontalKept() throws {
        for vertical: Int32 in [3, -3, 1, -1, 12] {
            let e = try mouseEvent(vertical: vertical, horizontal: 2)
            let before = Values(e)
            XCTAssertNotEqual(before.line1, 0)
            XCTAssertNotEqual(before.point1, 0)

            XCTAssertEqual(ScrollReversal.reverseVerticalIfMouse(e), .mouse)

            let after = Values(e)
            XCTAssertEqual(after.line1, -before.line1, "줄 값 (\(vertical))")
            XCTAssertEqual(after.fixed1, -before.fixed1, accuracy: 0.0001, "고정소수 값 (\(vertical))")
            XCTAssertEqual(after.point1, -before.point1, "픽셀 값 (\(vertical))")
            XCTAssertEqual(after.line2, before.line2, "가로 줄 값")
            XCTAssertEqual(after.fixed2, before.fixed2, accuracy: 0.0001, "가로 고정소수 값")
            XCTAssertEqual(after.point2, before.point2, "가로 픽셀 값")
        }
    }

    func testReversingTwiceRestoresOriginal() throws {
        let e = try mouseEvent(vertical: 5, horizontal: -1)
        let before = Values(e)
        ScrollReversal.reverseVerticalIfMouse(e)
        ScrollReversal.reverseVerticalIfMouse(e)
        XCTAssertEqual(Values(e), before)
    }

    func testTrackpadEventIsUntouched() throws {
        for vertical: Int32 in [30, -30, 1, -1] {
            let e = try trackpadEvent(vertical: vertical, horizontal: 7)
            let before = Values(e)
            XCTAssertEqual(ScrollReversal.reverseVerticalIfMouse(e), .trackpad)
            XCTAssertEqual(Values(e), before, "트랙패드 이벤트 값이 바뀌면 안 된다 (\(vertical))")
        }
    }

    func testNonScrollEventIsIgnored() throws {
        let e = try XCTUnwrap(CGEvent(
            mouseEventSource: nil, mouseType: .mouseMoved,
            mouseCursorPosition: CGPoint(x: 10, y: 10), mouseButton: .left))
        XCTAssertNil(ScrollReversal.reverseVerticalIfMouse(e))
    }

    /// 앱이 실제로 읽는 NSEvent 값도 뒤집히는지 본다.
    func testAppKitSeesReversedDirection() throws {
        let original = try XCTUnwrap(NSEvent(cgEvent: try mouseEvent(vertical: 3)))
        XCTAssertFalse(original.hasPreciseScrollingDeltas)
        XCTAssertGreaterThan(original.scrollingDeltaY, 0)
        XCTAssertGreaterThan(original.deltaY, 0)

        let e = try mouseEvent(vertical: 3)
        ScrollReversal.reverseVerticalIfMouse(e)
        let reversed = try XCTUnwrap(NSEvent(cgEvent: e))
        XCTAssertEqual(reversed.scrollingDeltaY, -original.scrollingDeltaY, accuracy: 0.0001)
        XCTAssertEqual(reversed.deltaY, -original.deltaY, accuracy: 0.0001)
        XCTAssertFalse(reversed.hasPreciseScrollingDeltas)
    }
}
