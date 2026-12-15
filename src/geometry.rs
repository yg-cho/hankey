//! Window placement arithmetic in Cocoa coordinates: origin at the bottom-left of the
//! primary display, y grows upward. No I/O.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn max_x(self) -> f64 {
        self.x + self.w
    }

    pub fn max_y(self) -> f64 {
        self.y + self.h
    }

    pub fn mid_x(self) -> f64 {
        self.x + self.w / 2.0
    }

    pub fn mid_y(self) -> f64 {
        self.y + self.h / 2.0
    }

    pub fn contains(self, other: Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.max_x() <= self.max_x()
            && other.max_y() <= self.max_y()
    }

    fn overlap_area(self, other: Rect) -> f64 {
        let w = self.max_x().min(other.max_x()) - self.x.max(other.x);
        let h = self.max_y().min(other.max_y()) - self.y.max(other.y);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    LeftHalf,
    RightHalf,
    TopHalf,
    BottomHalf,
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
    NextThird,
    PreviousThird,
    Fullscreen,
    Center,
    Larger,
    Smaller,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

/// How far apart two midpoints may be and still count as the same position.
const CENTER_TOLERANCE: f64 = 1.0;
/// A window this close to an edge of the visible frame counts as touching it.
const EDGE_TOLERANCE: f64 = 5.0;
/// Points added to (or taken from) each side length by one Larger (Smaller) step.
const RESIZE_STEP: f64 = 30.0;

fn half(length: f64) -> f64 {
    (length / 2.0).floor()
}

fn two_thirds(length: f64) -> f64 {
    (length * 2.0 / 3.0).floor()
}

fn third(length: f64) -> f64 {
    (length / 3.0).floor()
}

fn quarter(length: f64) -> f64 {
    (length / 4.0).floor()
}

/// Where `window` goes for `placement` on a display whose visible frame is `visible`.
pub fn place(placement: Placement, window: Rect, visible: Rect) -> Rect {
    let v = visible;
    match placement {
        Placement::LeftHalf => {
            let half_rect = Rect { w: half(v.w), ..v };
            cycle(window, v, half_rect, Axis::Width, Pin::Start)
        }
        Placement::RightHalf => {
            let w = half(v.w);
            let half_rect = Rect { x: v.x + w, w, ..v };
            cycle(window, v, half_rect, Axis::Width, Pin::End)
        }
        Placement::TopHalf => {
            let h = half(v.h);
            let half_rect = Rect {
                y: v.y + (h + v.h % 2.0),
                h,
                ..v
            };
            cycle(window, v, half_rect, Axis::Height, Pin::End)
        }
        Placement::BottomHalf => {
            let half_rect = Rect { h: half(v.h), ..v };
            cycle(window, v, half_rect, Axis::Height, Pin::Start)
        }
        Placement::UpperLeft => cycle(window, v, upper_quarter(v, v.x), Axis::Width, Pin::Start),
        Placement::UpperRight => {
            let x = v.x + half(v.w);
            cycle(window, v, upper_quarter(v, x), Axis::Width, Pin::End)
        }
        Placement::LowerLeft => cycle(window, v, lower_quarter(v, v.x), Axis::Width, Pin::Start),
        Placement::LowerRight => {
            let x = v.x + half(v.w);
            cycle(window, v, lower_quarter(v, x), Axis::Width, Pin::End)
        }
        Placement::NextThird => step_third(window, v, Direction::Next),
        Placement::PreviousThird => step_third(window, v, Direction::Previous),
        Placement::Fullscreen => v,
        Placement::Center => center(window, v),
        Placement::Larger => resize(window, v, RESIZE_STEP),
        Placement::Smaller => resize(window, v, -RESIZE_STEP),
    }
}

/// Where `window` goes when it moves onto a display whose visible frame is `dest`:
/// centered when it fits, otherwise the whole visible frame.
pub fn move_to_display(window: Rect, dest: Rect) -> Rect {
    if window.w <= dest.w && window.h <= dest.h {
        center(window, dest)
    } else {
        dest
    }
}

/// `window` moved, not resized, so it lies inside `visible`. A window wider than `visible`
/// keeps its left edge on screen and one taller keeps its top edge on screen.
pub fn shift_inside(window: Rect, visible: Rect) -> Rect {
    let mut r = window;
    if r.max_x() > visible.max_x() {
        r.x = visible.max_x() - r.w;
    }
    if r.x < visible.x {
        r.x = visible.x;
    }
    if r.y < visible.y {
        r.y = visible.y;
    }
    if r.max_y() > visible.max_y() {
        r.y = visible.max_y() - r.h;
    }
    r
}

/// Index of the display whose frame overlaps `window` most, or the primary display
/// (index 0) when it overlaps none.
pub fn display_index(window: Rect, frames: &[Rect]) -> usize {
    let mut best = 0;
    let mut best_area = 0.0;
    for (i, frame) in frames.iter().enumerate() {
        let area = frame.overlap_area(window);
        if area > best_area {
            best = i;
            best_area = area;
        }
    }
    best
}

/// The display after or before `index` in a list of `count`, wrapping around.
/// `None` when there is no other display.
pub fn neighbor(index: usize, count: usize, direction: Direction) -> Option<usize> {
    if count < 2 {
        return None;
    }
    Some(match direction {
        Direction::Next => (index + 1) % count,
        Direction::Previous => (index + count - 1) % count,
    })
}

#[derive(Clone, Copy)]
enum Axis {
    Width,
    Height,
}

/// Which edge of the visible frame a shrinking or growing rect stays attached to:
/// left or bottom for `Start`, right or top for `End`.
#[derive(Clone, Copy)]
enum Pin {
    Start,
    End,
}

fn upper_quarter(v: Rect, x: f64) -> Rect {
    Rect {
        x,
        y: v.y + half(v.h) + v.h % 2.0,
        w: half(v.w),
        h: half(v.h),
    }
}

fn lower_quarter(v: Rect, x: f64) -> Rect {
    Rect {
        x,
        w: half(v.w),
        h: half(v.h),
        ..v
    }
}

/// `window` sits inside `area` with both midpoints within the tolerance.
fn centered_within(area: Rect, window: Rect) -> bool {
    area.contains(window)
        && (window.mid_x() - area.mid_x()).abs() <= CENTER_TOLERANCE
        && (window.mid_y() - area.mid_y()).abs() <= CENTER_TOLERANCE
}

/// Repeating a half or quarter placement walks its `axis` length through
/// 1/2, 2/3 and 1/3 of the visible frame, then back to 1/2.
fn cycle(window: Rect, v: Rect, half_rect: Rect, axis: Axis, pin: Pin) -> Rect {
    let full = match axis {
        Axis::Width => v.w,
        Axis::Height => v.h,
    };
    let two_thirds_rect = resize_along(half_rect, v, axis, pin, two_thirds(full));
    if centered_within(half_rect, window) {
        return two_thirds_rect;
    }
    if centered_within(two_thirds_rect, window) {
        return resize_along(half_rect, v, axis, pin, third(full));
    }
    half_rect
}

fn resize_along(r: Rect, v: Rect, axis: Axis, pin: Pin, length: f64) -> Rect {
    match (axis, pin) {
        (Axis::Width, Pin::Start) => Rect { w: length, ..r },
        (Axis::Width, Pin::End) => Rect {
            x: v.x + v.w - length,
            w: length,
            ..r
        },
        (Axis::Height, Pin::Start) => Rect { h: length, ..r },
        (Axis::Height, Pin::End) => Rect {
            y: v.y + v.h - length,
            h: length,
            ..r
        },
    }
}

/// The six thirds in visiting order: three columns left to right, then three rows top
/// to bottom.
fn thirds(v: Rect) -> [Rect; 6] {
    let w = third(v.w);
    let h = third(v.h);
    let column = |i: f64| Rect {
        x: v.x + w * i,
        w,
        ..v
    };
    let row = |i: f64| Rect {
        y: v.y + v.h - h * (i + 1.0),
        h,
        ..v
    };
    [
        column(0.0),
        column(1.0),
        column(2.0),
        row(0.0),
        row(1.0),
        row(2.0),
    ]
}

fn step_third(window: Rect, v: Rect, direction: Direction) -> Rect {
    let thirds = thirds(v);
    let Some(current) = thirds.iter().position(|t| centered_within(*t, window)) else {
        return thirds[0];
    };
    let next = match direction {
        Direction::Next => (current + 1) % thirds.len(),
        Direction::Previous => (current + thirds.len() - 1) % thirds.len(),
    };
    thirds[next]
}

fn center(window: Rect, v: Rect) -> Rect {
    Rect {
        x: half(v.w) - half(window.w) + v.x,
        y: half(v.h) - half(window.h) + v.y,
        ..window
    }
}

/// Which edges of the visible frame a window touches, within `EDGE_TOLERANCE`.
struct Edges {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

impl Edges {
    fn of(window: Rect, v: Rect) -> Edges {
        let touches = |gap: f64| gap.abs() <= EDGE_TOLERANCE;
        Edges {
            left: touches(window.x - v.x),
            right: touches(window.max_x() - v.max_x()),
            top: touches(window.max_y() - v.max_y()),
            bottom: touches(window.y - v.y),
        }
    }

    fn all(&self) -> bool {
        self.left && self.right && self.top && self.bottom
    }
}

/// Grows (positive `step`) or shrinks a window around its center. A window touching an
/// edge stays on that edge, and a window touching both opposite edges keeps spanning them.
/// A result at or below a quarter of the visible frame leaves the window unchanged.
fn resize(window: Rect, v: Rect, step: f64) -> Rect {
    let edges = Edges::of(window, v);
    let mut r = window;

    r.w += step;
    r.x -= half(step);
    if edges.right {
        r.x = v.max_x() - r.w;
        if edges.left {
            r.w = v.w;
        }
    }
    if edges.left {
        r.x = v.x;
    }
    if r.w >= v.w {
        r.w = v.w;
    }

    r.h += step;
    r.y -= half(step);
    if edges.top {
        r.y = v.max_y() - r.h;
        if edges.bottom {
            r.h = v.h;
        }
    }
    if edges.bottom {
        r.y = v.y;
    }
    if r.h >= v.h {
        r.h = v.h;
        r.y = window.y;
    }

    if edges.all() && step < 0.0 {
        r = Rect {
            x: window.x - half(step),
            y: window.y - half(step),
            w: window.w + step,
            h: window.h + step,
        };
    }

    if r.w <= quarter(v.w) || r.h <= quarter(v.h) {
        return window;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 875.0,
    };

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn left_half_repeats_through_two_thirds_and_one_third() {
        let start = r(100.0, 100.0, 300.0, 200.0);
        let a = place(Placement::LeftHalf, start, V);
        assert_eq!(a, r(0.0, 0.0, 720.0, 875.0));
        let b = place(Placement::LeftHalf, a, V);
        assert_eq!(b, r(0.0, 0.0, 960.0, 875.0));
        let c = place(Placement::LeftHalf, b, V);
        assert_eq!(c, r(0.0, 0.0, 480.0, 875.0));
        assert_eq!(place(Placement::LeftHalf, c, V), a);
    }

    #[test]
    fn top_half_on_an_odd_height_leaves_the_extra_point_below() {
        let a = place(Placement::TopHalf, r(0.0, 0.0, 10.0, 10.0), V);
        assert_eq!(a, r(0.0, 438.0, 1440.0, 437.0));
        assert_eq!(a.max_y(), V.max_y());
    }

    #[test]
    fn right_half_two_thirds_stays_on_the_right_edge() {
        let a = place(Placement::RightHalf, r(0.0, 0.0, 10.0, 10.0), V);
        let b = place(Placement::RightHalf, a, V);
        assert_eq!(b, r(480.0, 0.0, 960.0, 875.0));
    }

    #[test]
    fn next_third_walks_columns_then_rows_and_wraps() {
        let mut w = r(5.0, 5.0, 100.0, 100.0);
        let mut seen = Vec::new();
        for _ in 0..7 {
            w = place(Placement::NextThird, w, V);
            seen.push(w);
        }
        assert_eq!(seen[0], r(0.0, 0.0, 480.0, 875.0));
        assert_eq!(seen[2], r(960.0, 0.0, 480.0, 875.0));
        assert_eq!(seen[3], r(0.0, 584.0, 1440.0, 291.0));
        assert_eq!(seen[5], r(0.0, 2.0, 1440.0, 291.0));
        assert_eq!(seen[6], seen[0]);
    }

    #[test]
    fn previous_third_from_the_first_column_goes_to_the_bottom_row() {
        let first = r(0.0, 0.0, 480.0, 875.0);
        assert_eq!(
            place(Placement::PreviousThird, first, V),
            r(0.0, 2.0, 1440.0, 291.0)
        );
    }

    #[test]
    fn center_keeps_size() {
        assert_eq!(
            place(Placement::Center, r(3.0, 4.0, 401.0, 301.0), V),
            r(520.0, 287.0, 401.0, 301.0)
        );
    }

    #[test]
    fn larger_grows_around_the_center_and_smaller_undoes_it() {
        let w = r(500.0, 300.0, 400.0, 300.0);
        let big = place(Placement::Larger, w, V);
        assert_eq!(big, r(485.0, 285.0, 430.0, 330.0));
        assert_eq!(place(Placement::Smaller, big, V), w);
    }

    #[test]
    fn larger_keeps_a_window_on_the_edge_it_touches() {
        let w = r(1040.0, 300.0, 400.0, 300.0);
        assert_eq!(
            place(Placement::Larger, w, V),
            r(1010.0, 285.0, 430.0, 330.0)
        );
    }

    #[test]
    fn smaller_stops_above_a_quarter_of_the_screen() {
        let w = r(500.0, 300.0, 380.0, 240.0);
        assert_eq!(place(Placement::Smaller, w, V), w);
    }

    #[test]
    fn smaller_shrinks_a_fullscreen_window_around_its_center() {
        assert_eq!(
            place(Placement::Smaller, V, V),
            r(15.0, 15.0, 1410.0, 845.0)
        );
    }

    #[test]
    fn display_move_centers_a_window_that_fits_and_fills_otherwise() {
        let dest = r(1440.0, -200.0, 1920.0, 1055.0);
        assert_eq!(
            move_to_display(r(0.0, 0.0, 800.0, 600.0), dest),
            r(2000.0, 27.0, 800.0, 600.0)
        );
        assert_eq!(move_to_display(r(0.0, 0.0, 2000.0, 600.0), dest), dest);
    }

    #[test]
    fn display_index_picks_the_largest_overlap_or_the_primary() {
        let frames = [r(0.0, 0.0, 1440.0, 900.0), r(1440.0, 0.0, 1920.0, 1080.0)];
        assert_eq!(display_index(r(1500.0, 10.0, 100.0, 100.0), &frames), 1);
        assert_eq!(display_index(r(1400.0, 10.0, 100.0, 100.0), &frames), 1);
        assert_eq!(display_index(r(1300.0, 10.0, 200.0, 100.0), &frames), 0);
        assert_eq!(display_index(r(-900.0, -900.0, 10.0, 10.0), &frames), 0);
    }

    #[test]
    fn shift_inside_pulls_an_overhanging_window_back_without_resizing() {
        let right_third_too_wide = r(960.0, 0.0, 600.0, 875.0);
        assert_eq!(
            shift_inside(right_third_too_wide, V),
            r(840.0, 0.0, 600.0, 875.0)
        );
        let below = r(10.0, -50.0, 400.0, 300.0);
        assert_eq!(shift_inside(below, V), r(10.0, 0.0, 400.0, 300.0));
        let inside = r(10.0, 10.0, 400.0, 300.0);
        assert_eq!(shift_inside(inside, V), inside);
    }

    #[test]
    fn shift_inside_keeps_the_left_and_top_edges_of_an_oversized_window() {
        let huge = r(-100.0, -100.0, 2000.0, 1000.0);
        assert_eq!(shift_inside(huge, V), r(0.0, -125.0, 2000.0, 1000.0));
    }

    #[test]
    fn neighbor_wraps_and_needs_a_second_display() {
        assert_eq!(neighbor(0, 2, Direction::Next), Some(1));
        assert_eq!(neighbor(0, 2, Direction::Previous), Some(1));
        assert_eq!(neighbor(2, 3, Direction::Next), Some(0));
        assert_eq!(neighbor(0, 1, Direction::Next), None);
    }
}
