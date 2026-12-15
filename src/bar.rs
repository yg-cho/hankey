use crate::action::{ACTIONS, ActionSpec};
use crate::ax;
use crate::config::Shortcut;
use crate::keys::{Binding, Modifiers};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEventModifierFlags, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::NSString;
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

pub const TITLE: &str = "◧";
pub const REQUEST_PERMISSION: &str = "권한 요청…";
pub const OPEN_CONFIG: &str = "설정 파일 열기";
pub const QUIT: &str = "종료";

pub fn permission_title(trusted: bool) -> &'static str {
    if trusted {
        "손쉬운 사용 권한 있음"
    } else {
        "손쉬운 사용 권한 없음"
    }
}

#[derive(Debug, PartialEq)]
pub enum Row {
    Action {
        spec: &'static ActionSpec,
        binding: Option<Binding>,
    },
    Separator,
    Permission,
    RequestPermission,
    OpenConfig,
    Quit,
}

pub fn rows(shortcuts: &[Shortcut]) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, spec) in ACTIONS.iter().enumerate() {
        if i > 0 && ACTIONS[i - 1].group != spec.group {
            rows.push(Row::Separator);
        }
        let binding = shortcuts.iter().find(|s| s.spec == spec).map(|s| s.binding);
        rows.push(Row::Action { spec, binding });
    }
    rows.extend([
        Row::Separator,
        Row::Permission,
        Row::RequestPermission,
        Row::Separator,
        Row::OpenConfig,
        Row::Quit,
    ]);
    rows
}

pub type Perform = Rc<dyn Fn(&'static ActionSpec)>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = &'static ActionSpec]
    struct ActionBox;
);

impl ActionBox {
    fn new(mtm: MainThreadMarker, spec: &'static ActionSpec) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(spec);
        unsafe { msg_send![super(this), init] }
    }
}

struct Ivars {
    perform: Perform,
    config: Option<PathBuf>,
    permission: Retained<NSMenuItem>,
    request: Retained<NSMenuItem>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Controller;

    impl Controller {
        #[unsafe(method(perform:))]
        fn perform(&self, sender: &NSMenuItem) {
            let spec = sender
                .representedObject()
                .and_then(|value| value.downcast_ref::<ActionBox>().map(|b| *b.ivars()));
            if let Some(spec) = spec {
                (self.ivars().perform)(spec);
            }
        }

        #[unsafe(method(requestPermission:))]
        fn request_permission(&self, _sender: &AnyObject) {
            ax::prompt_for_trust();
        }

        #[unsafe(method(openConfig:))]
        fn open_config(&self, _sender: &AnyObject) {
            if let Some(path) = &self.ivars().config
                && let Err(e) = Command::new("/usr/bin/open").arg("-t").arg(path).status()
            {
                eprintln!("jari: {} 열기 실패: {e}", path.display());
            }
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: &AnyObject) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        // NSMenuDelegate method, absent from objc2-app-kit. With it present, AppKit asks
        // it instead of matching the items' key equivalents, so a key press never runs a
        // row; the Carbon hot keys do.
        #[unsafe(method(menuHasKeyEquivalent:forEvent:target:action:))]
        fn menu_has_key_equivalent(
            &self,
            _menu: &NSMenu,
            _event: &AnyObject,
            _target: *mut c_void,
            _action: *mut c_void,
        ) -> bool {
            false
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSMenuDelegate for Controller {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            self.show_permission();
        }
    }
);

impl Controller {
    fn show_permission(&self) {
        let trusted = ax::is_trusted();
        let ivars = self.ivars();
        ivars
            .permission
            .setTitle(&NSString::from_str(permission_title(trusted)));
        ivars.request.setHidden(trusted);
    }
}

pub struct Bar {
    _status: Retained<NSStatusItem>,
    _controller: Retained<Controller>,
}

fn item(mtm: MainThreadMarker, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &NSString::from_str(title),
            action,
            &NSString::new(),
        )
    }
}

fn modifier_flags(modifiers: Modifiers, keypad: bool) -> NSEventModifierFlags {
    let mut flags = NSEventModifierFlags::empty();
    for (carbon, appkit) in [
        (Modifiers::CTRL, NSEventModifierFlags::Control),
        (Modifiers::ALT, NSEventModifierFlags::Option),
        (Modifiers::SHIFT, NSEventModifierFlags::Shift),
        (Modifiers::CMD, NSEventModifierFlags::Command),
    ] {
        if modifiers.has(carbon) {
            flags |= appkit;
        }
    }
    if keypad {
        flags |= NSEventModifierFlags::NumericPad;
    }
    flags
}

pub fn show(
    mtm: MainThreadMarker,
    shortcuts: &[Shortcut],
    config: Option<PathBuf>,
    perform: Perform,
) -> Bar {
    let permission = item(mtm, permission_title(false), None);
    permission.setEnabled(false);
    let request = item(mtm, REQUEST_PERMISSION, Some(sel!(requestPermission:)));
    let can_open = config.is_some();
    let controller: Retained<Controller> = {
        let this = Controller::alloc(mtm).set_ivars(Ivars {
            perform,
            config,
            permission: permission.clone(),
            request: request.clone(),
        });
        unsafe { msg_send![super(this), init] }
    };

    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for row in rows(shortcuts) {
        let entry = match row {
            Row::Action { spec, binding } => {
                let entry = item(mtm, spec.label, Some(sel!(perform:)));
                if let Some(binding) = binding {
                    let (key, keypad) = binding.key_equivalent();
                    entry.setKeyEquivalent(&NSString::from_str(&key.to_string()));
                    entry.setKeyEquivalentModifierMask(modifier_flags(binding.modifiers, keypad));
                }
                unsafe { entry.setRepresentedObject(Some(&ActionBox::new(mtm, spec))) };
                entry
            }
            Row::Separator => NSMenuItem::separatorItem(mtm),
            Row::Permission => permission.clone(),
            Row::RequestPermission => request.clone(),
            Row::OpenConfig => {
                let entry = item(mtm, OPEN_CONFIG, Some(sel!(openConfig:)));
                entry.setEnabled(can_open);
                entry
            }
            Row::Quit => item(mtm, QUIT, Some(sel!(quit:))),
        };
        if entry.action().is_some() {
            unsafe { entry.setTarget(Some(&controller)) };
        }
        menu.addItem(&entry);
    }
    menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    controller.show_permission();

    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = status.button(mtm) {
        button.setTitle(&NSString::from_str(TITLE));
    }
    status.setMenu(Some(&menu));
    Bar {
        _status: status,
        _controller: controller,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::by_config_name;
    use crate::config;

    fn action_rows(rows: &[Row]) -> Vec<(&'static str, Option<String>)> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Action { spec, binding } => Some((spec.label, binding.map(|b| b.to_string()))),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn eighteen_action_rows_in_spectacle_groups_then_the_fixed_rows() {
        let rows = rows(&config::defaults());
        let shape: Vec<&str> = rows
            .iter()
            .map(|row| match row {
                Row::Action { spec, .. } => spec.label,
                Row::Separator => "-",
                Row::Permission => "permission",
                Row::RequestPermission => "request",
                Row::OpenConfig => "config",
                Row::Quit => "quit",
            })
            .collect();
        assert_eq!(
            shape,
            [
                "가운데",
                "전체",
                "-",
                "왼쪽 절반",
                "오른쪽 절반",
                "위 절반",
                "아래 절반",
                "-",
                "왼쪽 위",
                "왼쪽 아래",
                "오른쪽 위",
                "오른쪽 아래",
                "-",
                "다음 디스플레이",
                "이전 디스플레이",
                "-",
                "다음 3등분",
                "이전 3등분",
                "-",
                "크게",
                "작게",
                "-",
                "되돌리기",
                "다시 실행",
                "-",
                "permission",
                "request",
                "-",
                "config",
                "quit",
            ]
        );
    }

    #[test]
    fn each_row_shows_the_configured_shortcut_not_the_default() {
        let shortcuts = config::parse(
            r#"[
              { "shortcut_name": "MoveToLeftHalf", "shortcut_key_binding": "ctrl+alt+shift+cmd+f13" },
              { "shortcut_name": "MoveToCenter", "shortcut_key_binding": "cmd+keypad5" }
            ]"#,
        )
        .unwrap();
        let rows = action_rows(&rows(&shortcuts));
        assert_eq!(rows.len(), 18);
        assert_eq!(rows[0], ("가운데", Some("cmd+keypad5".into())));
        assert_eq!(
            rows[2],
            ("왼쪽 절반", Some("ctrl+alt+shift+cmd+f13".into()))
        );
        let unbound = rows.iter().filter(|(_, keys)| keys.is_none()).count();
        assert_eq!(unbound, 16);
    }

    #[test]
    fn an_action_without_a_shortcut_still_gets_a_row() {
        let rows = rows(&[]);
        let fullscreen = by_config_name("MoveToFullscreen").unwrap();
        assert!(rows.contains(&Row::Action {
            spec: fullscreen,
            binding: None
        }));
        assert_eq!(action_rows(&rows).len(), 18);
    }

    #[test]
    fn default_shortcuts_land_on_their_own_rows() {
        for (spec, (label, keys)) in ACTIONS.iter().zip(action_rows(&rows(&config::defaults()))) {
            assert_eq!(label, spec.label);
            assert_eq!(keys.as_deref(), Some(spec.default_binding));
        }
    }

    #[test]
    fn modifiers_map_to_appkit_flags() {
        let all = Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::CMD;
        assert_eq!(
            modifier_flags(all, false),
            NSEventModifierFlags::Control
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Shift
                | NSEventModifierFlags::Command
        );
        assert_eq!(
            modifier_flags(Modifiers::CMD, true),
            NSEventModifierFlags::Command | NSEventModifierFlags::NumericPad
        );
    }
}
