use std::cell::RefCell;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityElement, NSAccessibilityGroupRole,
    NSAccessibilityStaticTextRole, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSAttributedStringNSStringDrawing, NSBezierPath,
    NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSCompositingOperation,
    NSDeviceRGBColorSpace, NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSForegroundColorAttributeName, NSImage, NSImageSymbolConfiguration,
    NSLineJoinStyle, NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSPoint, NSRect, NSSize, NSString,
};
use salpi::bar::{Bar, Level, Panel, Section};
use salpi::history;

pub const WIDTH: f64 = 300.0;
const PAD_X: f64 = 16.0;
const CONTENT: f64 = WIDTH - 2.0 * PAD_X;
const PAD_Y: f64 = 9.0;
const HEADER: f64 = 22.0;
const ICON: f64 = 18.0;
const BAR_GAP: f64 = 5.0;
const BAR: f64 = 5.0;
const TREND_GAP: f64 = 8.0;
const TREND: f64 = 28.0;
const LINES_GAP: f64 = 9.0;
const LABEL_SIZE: f64 = 10.5;
const LABEL_LINE: f64 = 13.0;
const VALUE_SIZE: f64 = 12.5;
const VALUE_LINE: f64 = 16.0;
const LINE_GAP: f64 = 6.0;

pub struct Ivars {
    panel: RefCell<Panel>,
    /// Fill the window background first; only for `--render`, where no menu draws one.
    backdrop: bool,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct PanelView;

    impl PanelView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if self.ivars().backdrop {
                NSColor::windowBackgroundColor().setFill();
                NSBezierPath::fillRect(self.bounds());
            }
            // One device pixel: 0.5 pt on a 2x screen would vanish on a 1x one.
            let pixel = 1.0 / self.convertSizeToBacking(NSSize::new(1.0, 1.0)).width.max(1.0);
            draw(&self.ivars().panel.borrow(), pixel);
        }
    }
);

impl PanelView {
    pub fn new(mtm: MainThreadMarker, panel: Panel, backdrop: bool) -> Retained<Self> {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, height(&panel)));
        let this = Self::alloc(mtm).set_ivars(Ivars {
            panel: RefCell::new(Panel {
                sections: Vec::new(),
            }),
            backdrop,
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setAccessibilityElement(true);
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityGroupRole }));
        view.setAccessibilityLabel(Some(&NSString::from_str("요약")));
        view.set_panel(panel);
        view
    }

    /// Redraws only when a shown value changed.
    pub fn set_panel(&self, panel: Panel) {
        if *self.ivars().panel.borrow() == panel {
            return;
        }
        let h = height(&panel);
        if (self.frame().size.height - h).abs() > 0.5 {
            self.setFrameSize(NSSize::new(WIDTH, h));
        }
        let children: Vec<Retained<AnyObject>> = panel
            .sections
            .iter()
            .map(|s| unsafe {
                NSAccessibilityElement::accessibilityElementWithRole_frame_label_parent(
                    NSAccessibilityStaticTextRole,
                    NSRect::ZERO,
                    Some(&NSString::from_str(&s.text())),
                    Some(self),
                )
            })
            .collect();
        unsafe { self.setAccessibilityChildren(Some(&NSArray::from_retained_slice(&children))) };
        *self.ivars().panel.borrow_mut() = panel;
        self.setNeedsDisplay(true);
    }
}

fn section_height(s: &Section) -> f64 {
    let mut h = HEADER;
    if s.bar.is_some() {
        h += BAR_GAP + BAR;
    }
    if !s.history.is_empty() {
        h += TREND_GAP + TREND;
    }
    if !s.lines.is_empty() {
        let n = s.lines.len() as f64;
        h += LINES_GAP + n * (LABEL_LINE + VALUE_LINE) + (n - 1.0) * LINE_GAP;
    }
    h
}

fn height(panel: &Panel) -> f64 {
    panel
        .sections
        .iter()
        .map(|s| section_height(s) + 2.0 * PAD_Y)
        .sum::<f64>()
        + 4.0
}

fn level_color(level: Option<Level>) -> Retained<NSColor> {
    match level {
        Some(Level::Normal) => NSColor::systemGreenColor(),
        Some(Level::Elevated) => NSColor::systemOrangeColor(),
        Some(Level::High) => NSColor::systemRedColor(),
        None => NSColor::systemGrayColor(),
    }
}

fn text(s: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    let keys = [unsafe { NSFontAttributeName }, unsafe {
        NSForegroundColorAttributeName
    }];
    let values: [&AnyObject; 2] = [font, color];
    let attrs = NSDictionary::from_slices(&keys, &values);
    unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(s),
            Some(&attrs),
        )
    }
}

struct Fonts {
    title: Retained<NSFont>,
    value: Retained<NSFont>,
    label: Retained<NSFont>,
    fact: Retained<NSFont>,
}

fn draw(panel: &Panel, pixel: f64) {
    let fonts = Fonts {
        title: NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold }),
        value: NSFont::monospacedDigitSystemFontOfSize_weight(15.0, unsafe {
            NSFontWeightSemibold
        }),
        label: NSFont::systemFontOfSize_weight(LABEL_SIZE, unsafe { NSFontWeightRegular }),
        fact: NSFont::monospacedDigitSystemFontOfSize_weight(VALUE_SIZE, unsafe {
            NSFontWeightMedium
        }),
    };
    let mut y = 2.0;
    for (i, s) in panel.sections.iter().enumerate() {
        if i > 0 {
            NSColor::separatorColor().setFill();
            NSBezierPath::fillRect(NSRect::new(
                NSPoint::new(PAD_X, y - pixel / 2.0),
                NSSize::new(CONTENT, pixel),
            ));
        }
        y += PAD_Y;
        draw_section(s, y, &fonts);
        y += section_height(s) + PAD_Y;
    }
}

fn draw_section(s: &Section, top: f64, fonts: &Fonts) {
    let accent = level_color(s.bar.and_then(|b| b.level));
    draw_icon(s.icon, top + (HEADER - ICON) / 2.0);

    // Text draws from the top of its line box, so align the two baselines by ascender.
    let value_ascent = fonts.value.ascender();
    let baseline = top + (HEADER - fonts.value.pointSize() * 1.2) / 2.0 + value_ascent;
    let title = text(s.title, &fonts.title, &NSColor::labelColor());
    title.drawAtPoint(NSPoint::new(
        PAD_X + ICON + 7.0,
        baseline - fonts.title.ascender(),
    ));
    let value = text(&s.value, &fonts.value, &NSColor::labelColor());
    let width = value.size().width;
    value.drawAtPoint(NSPoint::new(WIDTH - PAD_X - width, baseline - value_ascent));

    let mut y = top + HEADER;
    if let Some(bar) = s.bar {
        y += BAR_GAP;
        draw_bar(bar, y, &accent);
        y += BAR;
    }
    if !s.history.is_empty() {
        y += TREND_GAP;
        draw_trend(&s.history, y, &accent);
        y += TREND;
    }
    if !s.lines.is_empty() {
        y += LINES_GAP;
        // One three-column grid for every section, so columns line up down the panel.
        let column = CONTENT / 3.0;
        for line in &s.lines {
            for (i, f) in line.iter().enumerate() {
                let x = PAD_X + column * i as f64;
                text(&f.label, &fonts.label, &NSColor::secondaryLabelColor())
                    .drawAtPoint(NSPoint::new(x, y));
                text(&f.value, &fonts.fact, &NSColor::labelColor())
                    .drawAtPoint(NSPoint::new(x, y + LABEL_LINE));
            }
            y += LABEL_LINE + VALUE_LINE + LINE_GAP;
        }
    }
}

fn draw_icon(name: &str, top: f64) {
    let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    ) else {
        return;
    };
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(13.0, unsafe {
        NSFontWeightRegular
    });
    let color = NSImageSymbolConfiguration::configurationWithHierarchicalColor(
        &NSColor::secondaryLabelColor(),
    );
    let Some(image) =
        image.imageWithSymbolConfiguration(&size.configurationByApplyingConfiguration(&color))
    else {
        return;
    };
    let s = image.size();
    let rect = NSRect::new(
        NSPoint::new(
            PAD_X + (ICON - s.width) / 2.0,
            top + (ICON - s.height) / 2.0,
        ),
        s,
    );
    unsafe {
        image.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            rect,
            NSRect::ZERO,
            NSCompositingOperation::SourceOver,
            1.0,
            true,
            None,
        )
    };
}

fn rounded(rect: NSRect) -> Retained<NSBezierPath> {
    let r = rect.size.height / 2.0;
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r)
}

fn draw_bar(bar: Bar, top: f64, color: &NSColor) {
    NSColor::quaternaryLabelColor().setFill();
    rounded(NSRect::new(
        NSPoint::new(PAD_X, top),
        NSSize::new(CONTENT, BAR),
    ))
    .fill();
    if bar.fraction > 0.0 {
        let w = (CONTENT * bar.fraction).max(BAR);
        color.setFill();
        rounded(NSRect::new(NSPoint::new(PAD_X, top), NSSize::new(w, BAR))).fill();
    }
}

fn draw_trend(values: &[u64], top: f64, color: &NSColor) {
    let bottom = top + TREND;
    NSColor::separatorColor().setFill();
    NSBezierPath::fillRect(NSRect::new(
        NSPoint::new(PAD_X, bottom - 0.5),
        NSSize::new(CONTENT, 0.5),
    ));
    if values.len() < 2 {
        return;
    }
    let step = CONTENT / (history::LEN - 1) as f64;
    let right = PAD_X + CONTENT;
    let point = |i: usize, v: u64| {
        let x = right - (values.len() - 1 - i) as f64 * step;
        NSPoint::new(x, bottom - 1.0 - v.min(100) as f64 / 100.0 * (TREND - 2.0))
    };
    let line = NSBezierPath::new();
    for (i, &v) in values.iter().enumerate() {
        if i == 0 {
            line.moveToPoint(point(i, v));
        } else {
            line.lineToPoint(point(i, v));
        }
    }
    let area = NSBezierPath::new();
    area.moveToPoint(NSPoint::new(point(0, 0).x, bottom));
    for (i, &v) in values.iter().enumerate() {
        area.lineToPoint(point(i, v));
    }
    area.lineToPoint(NSPoint::new(right, bottom));
    area.closePath();
    color.colorWithAlphaComponent(0.22).setFill();
    area.fill();
    line.setLineWidth(1.5);
    line.setLineJoinStyle(NSLineJoinStyle::Round);
    color.setStroke();
    line.stroke();
}

/// Draws `panel` at 2x into a PNG at `path`.
pub fn render(
    mtm: MainThreadMarker,
    panel: Panel,
    path: &Path,
    dark: Option<bool>,
) -> Result<(), String> {
    let view = PanelView::new(mtm, panel, true);
    if let Some(dark) = dark {
        let name = unsafe {
            if dark {
                NSAppearanceNameDarkAqua
            } else {
                NSAppearanceNameAqua
            }
        };
        view.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }
    let bounds = view.bounds();
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            (bounds.size.width * 2.0) as isize,
            (bounds.size.height * 2.0) as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }
    .ok_or("그림 버퍼를 만들 수 없습니다")?;
    rep.setSize(bounds.size);
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or("PNG 로 바꿀 수 없습니다")?;
    std::fs::write(path, png.to_vec()).map_err(|e| format!("{}: {e}", path.display()))
}
