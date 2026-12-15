use crate::config::Shortcut;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;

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
    fn RemoveEventHandler(handler: EventHandlerRef) -> OSStatus;
    fn UnregisterEventHotKey(hot_key: EventHotKeyRef) -> OSStatus;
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
const SIGNATURE: u32 = four_char_code(b"jari");

pub enum Event<'a> {
    Refused(&'a Shortcut, OSStatus),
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
    let listener = unsafe { &mut *user_data.cast::<Listener>() };
    if status == NO_ERR
        && id.signature == SIGNATURE
        && let Some(shortcut) = listener.shortcuts.get(id.id as usize)
    {
        (listener.on_event)(Event::Pressed(shortcut));
    }
    NO_ERR
}

struct HotKey(EventHotKeyRef);

impl HotKey {
    fn register(target: EventTargetRef, shortcut: &Shortcut, id: u32) -> Result<HotKey, OSStatus> {
        let id = EventHotKeyID {
            signature: SIGNATURE,
            id,
        };
        let mut hot_key: EventHotKeyRef = std::ptr::null_mut();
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
            Ok(HotKey(hot_key))
        } else {
            Err(status)
        }
    }
}

impl Drop for HotKey {
    fn drop(&mut self) {
        unsafe { UnregisterEventHotKey(self.0) };
    }
}

struct Handler<'l> {
    handler: EventHandlerRef,
    listener: PhantomData<&'l mut ()>,
}

impl<'l> Handler<'l> {
    fn install(
        target: EventTargetRef,
        listener: &'l mut Listener,
    ) -> Result<Handler<'l>, OSStatus> {
        let pressed = EventTypeSpec {
            event_class: EVENT_CLASS_KEYBOARD,
            event_kind: EVENT_HOT_KEY_PRESSED,
        };
        let listener: *mut Listener = listener;
        let mut handler: EventHandlerRef = std::ptr::null_mut();
        let status = unsafe {
            InstallEventHandler(
                target,
                on_hot_key,
                1,
                &pressed,
                listener.cast(),
                &mut handler,
            )
        };
        if status == NO_ERR {
            Ok(Handler {
                handler,
                listener: PhantomData,
            })
        } else {
            Err(status)
        }
    }
}

impl Drop for Handler<'_> {
    fn drop(&mut self) {
        unsafe { RemoveEventHandler(self.handler) };
    }
}

pub fn listen<'a>(
    mtm: MainThreadMarker,
    shortcuts: &'a [Shortcut],
    on_event: &'a mut dyn FnMut(Event<'a>),
) -> Result<(), HotkeyError> {
    let target = unsafe { GetApplicationEventTarget() };
    let mut hot_keys = Vec::new();
    for (index, shortcut) in shortcuts.iter().enumerate() {
        match HotKey::register(target, shortcut, index as u32) {
            Ok(hot_key) => hot_keys.push(hot_key),
            Err(status) => on_event(Event::Refused(shortcut, status)),
        }
    }
    if hot_keys.is_empty() {
        return Err(HotkeyError::NoneRegistered);
    }
    on_event(Event::Registered(hot_keys.len()));

    let mut listener = Listener {
        shortcuts,
        on_event,
    };
    let _handler = Handler::install(target, &mut listener).map_err(HotkeyError::Handler)?;

    // Carbon delivers hotkey events only to a process that pulls window server events;
    // a bare CFRunLoop never sees them.
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    app.run();
    Ok(())
}
