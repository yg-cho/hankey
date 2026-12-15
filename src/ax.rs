//! The window an action moves: found, read and written through the Accessibility API.

use crate::screens::AxRect;
use objc2_application_services::{AXError, AXIsProcessTrusted, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFBoolean, CFRetained, CFString, CFType, CGPoint, CGSize};
use std::ffi::c_void;
use std::fmt;
use std::ptr::NonNull;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The focused window of the frontmost application.
    Frontmost,
    /// The focused window of this process, for checks against a test window.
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
    // SAFETY: no arguments, reads the process's TCC state.
    unsafe { AXIsProcessTrusted() }
}

/// A window element. Equal elements are the same window.
#[derive(Debug, PartialEq)]
pub struct Window(CFRetained<AXUIElement>);

const FOCUSED_APPLICATION: &str = "AXFocusedApplication";
const FOCUSED_WINDOW: &str = "AXFocusedWindow";
const MAIN_WINDOW: &str = "AXMainWindow";
const WINDOWS: &str = "AXWindows";
const POSITION: &str = "AXPosition";
const SIZE: &str = "AXSize";
const FULL_SCREEN: &str = "AXFullScreen";

fn copy(element: &AXUIElement, attribute: &'static str) -> Result<CFRetained<CFType>, AxError> {
    let name = CFString::from_static_str(attribute);
    let mut value: *const CFType = std::ptr::null();
    // SAFETY: `value` is a valid out pointer; on success it holds a +1 reference.
    let code = unsafe { element.copy_attribute_value(&name, NonNull::from(&mut value)) };
    match NonNull::new(value.cast_mut()) {
        // SAFETY: a Copy-rule result, owned by us.
        Some(value) if code == AXError::Success => Ok(unsafe { CFRetained::from_raw(value) }),
        _ => Err(AxError::Call {
            attribute,
            code: code.0,
        }),
    }
}

fn set(element: &AXUIElement, attribute: &'static str, value: &CFType) -> Result<(), AxError> {
    let name = CFString::from_static_str(attribute);
    // SAFETY: position and size take AXValues of the matching type, which callers pass.
    let code = unsafe { element.set_attribute_value(&name, value) };
    if code == AXError::Success {
        Ok(())
    } else {
        Err(AxError::Call {
            attribute,
            code: code.0,
        })
    }
}

fn element(value: CFRetained<CFType>) -> Option<CFRetained<AXUIElement>> {
    value.downcast::<AXUIElement>().ok()
}

/// The application's focused window, else its main window, else its first window.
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
    // SAFETY: AXWindows holds AXUIElements.
    let windows = unsafe { CFRetained::cast_unchecked::<CFArray<AXUIElement>>(windows) };
    windows.get(0).map(Window).ok_or(AxError::NoWindow)
}

pub fn window(target: Target) -> Result<Window, AxError> {
    let app = match target {
        Target::Frontmost => {
            // SAFETY: plain constructor.
            let system = unsafe { AXUIElement::new_system_wide() };
            element(copy(&system, FOCUSED_APPLICATION)?).ok_or(AxError::NoWindow)?
        }
        // SAFETY: plain constructor; an unknown pid fails on first use.
        Target::Process(pid) => unsafe { AXUIElement::new_application(pid) },
    };
    window_of(&app)
}

fn point(value: CFRetained<CFType>, attribute: &'static str) -> Result<CGPoint, AxError> {
    let mut p = CGPoint::new(0.0, 0.0);
    read_value(
        value,
        attribute,
        AXValueType::CGPoint,
        NonNull::from(&mut p).cast(),
    )?;
    Ok(p)
}

fn size(value: CFRetained<CFType>, attribute: &'static str) -> Result<CGSize, AxError> {
    let mut s = CGSize::new(0.0, 0.0);
    read_value(
        value,
        attribute,
        AXValueType::CGSize,
        NonNull::from(&mut s).cast(),
    )?;
    Ok(s)
}

fn read_value(
    value: CFRetained<CFType>,
    attribute: &'static str,
    kind: AXValueType,
    out: NonNull<c_void>,
) -> Result<(), AxError> {
    let unreadable = || AxError::Call {
        attribute,
        code: AXError::IllegalArgument.0,
    };
    let value = value.downcast::<AXValue>().map_err(|_| unreadable())?;
    // SAFETY: `out` points at a value of the Rust type matching `kind`.
    if unsafe { value.value(kind, out) } {
        Ok(())
    } else {
        Err(unreadable())
    }
}

fn ax_value<T>(kind: AXValueType, value: &T) -> CFRetained<AXValue> {
    // SAFETY: `kind` names the C type `T` mirrors; AXValueCreate copies it.
    unsafe { AXValue::new(kind, NonNull::from(value).cast()) }.expect("AXValueCreate")
}

impl Window {
    pub fn frame(&self) -> Result<AxRect, AxError> {
        let p = point(copy(&self.0, POSITION)?, POSITION)?;
        let s = size(copy(&self.0, SIZE)?, SIZE)?;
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
        let size = ax_value(AXValueType::CGSize, &CGSize::new(r.w, r.h));
        let position = ax_value(AXValueType::CGPoint, &CGPoint::new(r.x, r.y));
        set(&self.0, SIZE, &size)?;
        set(&self.0, POSITION, &position)?;
        set(&self.0, SIZE, &size)
    }

    pub fn set_position(&self, x: f64, y: f64) -> Result<(), AxError> {
        let position = ax_value(AXValueType::CGPoint, &CGPoint::new(x, y));
        set(&self.0, POSITION, &position)
    }

    /// In macOS full screen mode, the window has a Space of its own.
    pub fn is_full_screen(&self) -> bool {
        copy(&self.0, FULL_SCREEN)
            .ok()
            .and_then(|v| v.downcast::<CFBoolean>().ok())
            .is_some_and(|b| b.as_bool())
    }
}
