//! Registers shortcuts as Carbon hotkeys and reports each press.

use crate::config::Shortcut;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use std::ffi::c_void;
use std::fmt;

type OSStatus = i32;
type EventTargetRef = *mut c_void;
type EventRef = *mut c_void;
type EventHandlerCallRef = *mut c_void;
type EventHandlerRef = *mut c_void;
type EventHotKeyRef = *mut c_void;
type EventHandlerUPP = extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> OSStatus;

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
#[derive(Default)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> EventTargetRef;
    fn InstallEventHandler(
        target: EventTargetRef,
        handler: EventHandlerUPP,
        num_types: usize,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut EventHandlerRef,
    ) -> OSStatus;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyID,
        target: EventTargetRef,
        options: u32,
        out_ref: *mut EventHotKeyRef,
    ) -> OSStatus;
    fn GetEventParameter(
        event: EventRef,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> OSStatus;
}

const fn four_char_code(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const NO_ERR: OSStatus = 0;
const EVENT_CLASS_KEYBOARD: u32 = four_char_code(b"keyb");
const EVENT_HOT_KEY_PRESSED: u32 = 5;
const EVENT_PARAM_DIRECT_OBJECT: u32 = four_char_code(b"----");
const TYPE_EVENT_HOT_KEY_ID: u32 = four_char_code(b"hkid");
/// Marks hotkey ids as ours.
const SIGNATURE: u32 = four_char_code(b"jari");

pub enum Event<'a> {
    /// A shortcut could not be registered, usually because another app holds its keys.
    Refused(&'a Shortcut, OSStatus),
    /// This many shortcuts are registered; presses follow.
    Registered(usize),
    Pressed(&'a Shortcut),
}

#[derive(Debug)]
pub enum HotkeyError {
    Handler(OSStatus),
    NoneRegistered,
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            HotkeyError::Handler(status) => {
                write!(f, "단축키 처리기 설치 실패 (OSStatus {status})")
            }
            HotkeyError::NoneRegistered => write!(f, "등록된 단축키 없음"),
        }
    }
}

struct Listener<'a> {
    shortcuts: &'a [Shortcut],
    on_event: &'a mut dyn FnMut(Event<'a>),
}

extern "C" fn on_hot_key(
    _: EventHandlerCallRef,
    event: EventRef,
    user_data: *mut c_void,
) -> OSStatus {
    let mut id = EventHotKeyID::default();
    // SAFETY: a hotkey-pressed event carries an EventHotKeyID as its direct object.
    let status = unsafe {
        GetEventParameter(
            event,
            EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            std::ptr::null_mut(),
            size_of::<EventHotKeyID>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    // SAFETY: `user_data` is the Listener that `listen` keeps alive while events run.
    let listener = unsafe { &mut *user_data.cast::<Listener>() };
    if status == NO_ERR
        && id.signature == SIGNATURE
        && let Some(shortcut) = listener.shortcuts.get(id.id as usize)
    {
        (listener.on_event)(Event::Pressed(shortcut));
    }
    NO_ERR
}

/// Registers `shortcuts` and runs the application event loop, reporting to `on_event`.
/// Returns only on failure.
pub fn listen<'a>(
    mtm: MainThreadMarker,
    shortcuts: &'a [Shortcut],
    on_event: &'a mut dyn FnMut(Event<'a>),
) -> Result<(), HotkeyError> {
    // SAFETY: no arguments.
    let target = unsafe { GetApplicationEventTarget() };
    let mut active = 0;
    for (index, shortcut) in shortcuts.iter().enumerate() {
        let id = EventHotKeyID {
            signature: SIGNATURE,
            id: index as u32,
        };
        let mut hot_key: EventHotKeyRef = std::ptr::null_mut();
        // SAFETY: plain values and a valid out pointer.
        let status = unsafe {
            RegisterEventHotKey(
                shortcut.binding.key_code,
                shortcut.binding.modifiers.bits(),
                id,
                target,
                0,
                &mut hot_key,
            )
        };
        if status == NO_ERR {
            active += 1;
        } else {
            on_event(Event::Refused(shortcut, status));
        }
    }
    if active == 0 {
        return Err(HotkeyError::NoneRegistered);
    }
    on_event(Event::Registered(active));

    let mut listener = Listener {
        shortcuts,
        on_event,
    };
    let pressed = EventTypeSpec {
        event_class: EVENT_CLASS_KEYBOARD,
        event_kind: EVENT_HOT_KEY_PRESSED,
    };
    // SAFETY: `listener` outlives the event loop below, and nothing else touches it
    // once the handler holds a pointer to it.
    let status = unsafe {
        InstallEventHandler(
            target,
            on_hot_key,
            1,
            &pressed,
            (&raw mut listener).cast(),
            std::ptr::null_mut(),
        )
    };
    if status != NO_ERR {
        return Err(HotkeyError::Handler(status));
    }

    // Carbon delivers hotkey events only to a process that pulls window server events;
    // a bare CFRunLoop never sees them.
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    app.run();
    Ok(())
}
