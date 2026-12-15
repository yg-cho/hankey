use crate::screens::AxRect;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType,
    kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGSize,
};
use std::fmt;
use std::ptr::NonNull;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Frontmost,
    Process(i32),
}

#[derive(Debug, PartialEq, Eq)]
pub enum AxError {
    NoWindow,
    Call { attribute: &'static str, code: i32 },
}

impl fmt::Display for AxError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            AxError::NoWindow => write!(f, "대상 창 없음"),
            AxError::Call { attribute, code } => {
                let reason = match AXError(*code) {
                    AXError::APIDisabled => "손쉬운 사용 권한 없음",
                    AXError::CannotComplete => "앱 응답 없음",
                    AXError::InvalidUIElement => "창이 닫힘",
                    AXError::AttributeUnsupported | AXError::NoValue => "지원하지 않는 창",
                    _ => "실패",
                };
                write!(f, "{attribute} {reason} (AXError {code})")
            }
        }
    }
}

pub fn is_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// macOS shows its Accessibility prompt only while the process is not trusted, and
/// shows it asynchronously.
pub fn prompt_for_trust() {
    let prompt = unsafe { kAXTrustedCheckOptionPrompt };
    let options = CFDictionary::from_slices(&[prompt], &[CFBoolean::new(true)]);
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
}

/// Equal AXUIElements are the same window, also across separate lookups.
#[derive(Debug, PartialEq)]
pub struct Window(CFRetained<AXUIElement>);

const FOCUSED_WINDOW: &str = "AXFocusedWindow";
const MAIN_WINDOW: &str = "AXMainWindow";
const WINDOWS: &str = "AXWindows";
const FULL_SCREEN: &str = "AXFullScreen";

fn copy(element: &AXUIElement, attribute: &'static str) -> Result<CFRetained<CFType>, AxError> {
    let name = CFString::from_static_str(attribute);
    let mut value: *const CFType = std::ptr::null();
    let code = unsafe { element.copy_attribute_value(&name, NonNull::from(&mut value)) };
    match NonNull::new(value.cast_mut()) {
        Some(value) if code == AXError::Success => Ok(unsafe { CFRetained::from_raw(value) }),
        _ => Err(AxError::Call {
            attribute,
            code: code.0,
        }),
    }
}

fn element(value: CFRetained<CFType>) -> Option<CFRetained<AXUIElement>> {
    value.downcast::<AXUIElement>().ok()
}

fn window_of(app: &AXUIElement) -> Result<Window, AxError> {
    for attribute in [FOCUSED_WINDOW, MAIN_WINDOW] {
        if let Some(window) = copy(app, attribute).ok().and_then(element) {
            return Ok(Window(window));
        }
    }
    let windows = copy(app, WINDOWS)
        .ok()
        .and_then(|v| v.downcast::<CFArray>().ok())
        .ok_or(AxError::NoWindow)?;
    // Accessibility values, array elements included, are always CF objects.
    let windows = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(windows) };
    windows
        .iter()
        .find_map(element)
        .map(Window)
        .ok_or(AxError::NoWindow)
}

pub fn window(target: Target) -> Result<Window, AxError> {
    let app = match target {
        Target::Frontmost => {
            // On macOS 27.0 the system-wide AXFocusedApplication can fail with kAXErrorNoValue
            // or kAXErrorCannotComplete while an app is frontmost; its pid from the workspace works.
            let front = NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .ok_or(AxError::NoWindow)?;
            unsafe { AXUIElement::new_application(front.processIdentifier()) }
        }
        Target::Process(pid) => unsafe { AXUIElement::new_application(pid) },
    };
    window_of(&app)
}

/// # Safety
///
/// Given `KIND`, AXValueCreate reads and AXValueGetValue writes a `Self` at the pointer
/// they get.
unsafe trait FrameAttribute: Copy + Default {
    const NAME: &'static str;
    const KIND: AXValueType;
}

unsafe impl FrameAttribute for CGPoint {
    const NAME: &'static str = "AXPosition";
    const KIND: AXValueType = AXValueType::CGPoint;
}

unsafe impl FrameAttribute for CGSize {
    const NAME: &'static str = "AXSize";
    const KIND: AXValueType = AXValueType::CGSize;
}

fn get<T: FrameAttribute>(element: &AXUIElement) -> Result<T, AxError> {
    let unreadable = AxError::Call {
        attribute: T::NAME,
        code: AXError::IllegalArgument.0,
    };
    let Ok(value) = copy(element, T::NAME)?.downcast::<AXValue>() else {
        return Err(unreadable);
    };
    let mut out = T::default();
    if unsafe { value.value(T::KIND, NonNull::from(&mut out).cast()) } {
        Ok(out)
    } else {
        Err(unreadable)
    }
}

fn set<T: FrameAttribute>(element: &AXUIElement, value: T) -> Result<(), AxError> {
    let value =
        unsafe { AXValue::new(T::KIND, NonNull::from(&value).cast()) }.expect("AXValueCreate");
    let name = CFString::from_static_str(T::NAME);
    let code = unsafe { element.set_attribute_value(&name, &value) };
    if code == AXError::Success {
        Ok(())
    } else {
        Err(AxError::Call {
            attribute: T::NAME,
            code: code.0,
        })
    }
}

impl Window {
    pub fn frame(&self) -> Result<AxRect, AxError> {
        let p: CGPoint = get(&self.0)?;
        let s: CGSize = get(&self.0)?;
        Ok(AxRect {
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
        })
    }

    /// Size, then position, then size again: the first size can be clamped to the
    /// display the window starts on.
    pub fn set_frame(&self, r: AxRect) -> Result<(), AxError> {
        let size = CGSize::new(r.w, r.h);
        set(&self.0, size)?;
        set(&self.0, CGPoint::new(r.x, r.y))?;
        set(&self.0, size)
    }

    pub fn set_position(&self, x: f64, y: f64) -> Result<(), AxError> {
        set(&self.0, CGPoint::new(x, y))
    }

    pub fn is_full_screen(&self) -> bool {
        copy(&self.0, FULL_SCREEN)
            .ok()
            .and_then(|v| v.downcast::<CFBoolean>().ok())
            .is_some_and(|b| b.as_bool())
    }
}
