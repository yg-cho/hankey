//! Displays and their visible frames, and conversion between Cocoa coordinates and
//! Accessibility coordinates.

use crate::geometry::Rect;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSScreen};
use objc2_foundation::NSRect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub frame: Rect,
    /// The frame minus the menu bar and the Dock.
    pub visible: Rect,
}

/// A rectangle in Accessibility coordinates: origin at the top-left of the primary
/// display, y grows downward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn rect(r: NSRect) -> Rect {
    Rect {
        x: r.origin.x,
        y: r.origin.y,
        w: r.size.width,
        h: r.size.height,
    }
}

/// All displays in `NSScreen.screens` order. AppKit puts the primary display, the one
/// with the menu bar and its frame at the Cocoa origin, first.
pub fn displays(mtm: MainThreadMarker) -> Vec<Display> {
    // Until NSApplication exists, AppKit leaves the menu bar of every display but the
    // primary inside that display's visible frame.
    NSApplication::sharedApplication(mtm);
    NSScreen::screens(mtm)
        .to_vec()
        .iter()
        .map(|screen| Display {
            frame: rect(screen.frame()),
            visible: rect(screen.visibleFrame()),
        })
        .collect()
}

/// Both systems share the x axis; y flips around the primary display's height.
pub fn to_cocoa(r: AxRect, primary_height: f64) -> Rect {
    Rect {
        x: r.x,
        y: primary_height - (r.y + r.h),
        w: r.w,
        h: r.h,
    }
}

pub fn to_ax(r: Rect, primary_height: f64) -> AxRect {
    AxRect {
        x: r.x,
        y: primary_height - (r.y + r.h),
        w: r.w,
        h: r.h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY_HEIGHT: f64 = 900.0;

    #[test]
    fn window_at_the_top_left_of_the_primary_display() {
        let ax = AxRect {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 300.0,
        };
        assert_eq!(
            to_cocoa(ax, PRIMARY_HEIGHT),
            Rect {
                x: 0.0,
                y: 600.0,
                w: 400.0,
                h: 300.0
            }
        );
    }

    #[test]
    fn window_on_a_display_below_the_primary_has_negative_cocoa_y() {
        let ax = AxRect {
            x: 100.0,
            y: 1000.0,
            w: 400.0,
            h: 300.0,
        };
        assert_eq!(to_cocoa(ax, PRIMARY_HEIGHT).y, -400.0);
    }

    #[test]
    fn window_on_a_display_above_the_primary_has_negative_ax_y() {
        let cocoa = Rect {
            x: 0.0,
            y: 1200.0,
            w: 400.0,
            h: 300.0,
        };
        assert_eq!(to_ax(cocoa, PRIMARY_HEIGHT).y, -600.0);
    }

    #[test]
    fn conversion_round_trips() {
        let ax = AxRect {
            x: -1920.0,
            y: 37.5,
            w: 801.0,
            h: 640.5,
        };
        assert_eq!(to_ax(to_cocoa(ax, PRIMARY_HEIGHT), PRIMARY_HEIGHT), ax);
    }
}
