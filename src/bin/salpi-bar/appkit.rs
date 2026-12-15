mod panel;

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSFontAttributeName, NSFontWeightRegular,
    NSForegroundColorAttributeName, NSMenu, NSMenuDelegate, NSMenuItem, NSMutableParagraphStyle,
    NSParagraphStyleAttributeName, NSStatusBar, NSStatusItem, NSTextAlignment, NSTextTab,
    NSVariableStatusItemLength,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSMutableAttributedString, NSRunLoop,
    NSRunLoopCommonModes, NSString, NSTimer, NSUserDefaults, ns_string,
};
use salpi::app::{Request, result_text};
use salpi::bar::{self, ActionItem, Frozen, Level, MenuState, Row, Segment, TitleStyle};
use salpi::collect::{Cadence, Sampler, Snapshot};
use salpi::control;
use salpi::history::Ring;
use salpi::readings::Readings;

use panel::PanelView;

pub const CADENCE: Cadence = Cadence {
    process_list_every: 1,
    volume_list_every: 10,
};
const CLOSED_TICK_SECS: f64 = 3.0;
const OPEN_TICK_SECS: f64 = 1.0;
const FULL_SAMPLE_EVERY_CLOSED_TICKS: u32 = 10;
const SLOW_READINGS_EVERY_OPEN_TICKS: u32 = 10;
/// Open ticks per trend point, so the CPU line keeps the closed tick's 3 s spacing.
const TREND_EVERY_OPEN_TICKS: u32 = 3;
/// Right tab stop for process values, inside the panel's width and clear of the submenu arrow.
const VALUE_TAB: f64 = 236.0;
pub const DEFAULTS: &str = "local.salpi-bar";

struct State {
    sampler: Sampler,
    readings: Readings,
    snap: Snapshot,
    cpu_history: Ring,
    menu: MenuState,
    ticks: u32,
    style: TitleStyle,
    title: Vec<Segment>,
    last_result: Option<String>,
    rows: Vec<Row>,
    items: Vec<Retained<NSMenuItem>>,
    /// Built on the first open and kept, so later opens reuse it.
    panel: Option<(Retained<NSMenuItem>, Retained<PanelView>)>,
    timer: Option<Retained<NSTimer>>,
}

struct Ivars {
    status: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    detail: Option<PathBuf>,
    defaults: Option<Retained<NSUserDefaults>>,
    state: RefCell<State>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Request]
    struct RequestBox;
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Controller;

    impl Controller {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            let mut st = self.ivars().state.borrow_mut();
            let st = &mut *st;
            st.ticks += 1;
            let trend_point = match st.menu {
                MenuState::Closed if !st.ticks.is_multiple_of(FULL_SAMPLE_EVERY_CLOSED_TICKS) => {
                    st.sampler.sample_cpu_mem(&mut st.snap);
                    st.readings.sample_split(&mut st.snap);
                    true
                }
                MenuState::Closed => {
                    st.sample(true);
                    true
                }
                MenuState::Open(_) => {
                    st.sample(st.ticks.is_multiple_of(SLOW_READINGS_EVERY_OPEN_TICKS));
                    st.ticks.is_multiple_of(TREND_EVERY_OPEN_TICKS)
                }
            };
            if trend_point {
                st.cpu_history.push(bar::cpu_busy(&st.snap).round() as u64);
            }
            if let MenuState::Open(frozen) = &st.menu {
                let rows = bar::rows(
                    &st.snap,
                    frozen,
                    st.last_result.as_deref(),
                    self.detail_available(),
                );
                if bar::same_shape(&st.rows, &rows) {
                    for (item, row) in st.items.iter().zip(&rows) {
                        if let Row::Process { name, value, .. } = row {
                            set_process_title(item, name, value);
                        }
                    }
                } else {
                    st.items = self.rebuild_menu(st, &rows);
                }
                st.rows = rows;
            }
            self.show_title(st);
        }

        #[unsafe(method(perform:))]
        fn perform(&self, sender: &AnyObject) {
            let Some(request) = sender
                .downcast_ref::<NSMenuItem>()
                .and_then(|item| item.representedObject())
                .and_then(|obj| obj.downcast_ref::<RequestBox>().map(|b| b.ivars().clone()))
            else {
                return;
            };
            let result = control::apply(&request);
            self.ivars().state.borrow_mut().last_result = Some(result_text(&request, result));
        }

        #[unsafe(method(chooseStyle:))]
        fn choose_style(&self, sender: &NSMenuItem) {
            let Some(&style) = usize::try_from(sender.tag())
                .ok()
                .and_then(|i| TitleStyle::ALL.get(i))
            else {
                return;
            };
            if let Some(defaults) = &self.ivars().defaults {
                unsafe { defaults.setObject_forKey(Some(&NSString::from_str(style.key())), style_key()) };
            }
            let mut st = self.ivars().state.borrow_mut();
            st.style = style;
            self.show_title(&mut st);
        }

        #[unsafe(method(openDetail:))]
        fn open_detail(&self, _sender: &AnyObject) {
            if let Some(path) = &self.ivars().detail {
                let _ = crate::detail_command(path).status();
            }
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: &AnyObject) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSMenuDelegate for Controller {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            {
                let mut st = self.ivars().state.borrow_mut();
                let st = &mut *st;
                st.sample(true);
                let frozen = Frozen::pick(&st.snap);
                let rows = bar::rows(
                    &st.snap,
                    &frozen,
                    st.last_result.as_deref(),
                    self.detail_available(),
                );
                // Every open gets a new panel view, drawn once. On macOS 27.0, drawing a menu
                // item's view a second time takes about 60 MB of graphics memory.
                st.panel = None;
                st.items = self.rebuild_menu(st, &rows);
                st.rows = rows;
                st.menu = MenuState::Open(frozen);
                st.ticks = 0;
                self.show_title(st);
            }
            self.restart_timer(OPEN_TICK_SECS);
        }

        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            {
                let mut st = self.ivars().state.borrow_mut();
                st.menu = MenuState::Closed;
                st.ticks = 0;
            }
            self.restart_timer(CLOSED_TICK_SECS);
        }
    }
);

impl State {
    /// `slow` adds the battery and network link, which change slowly.
    fn sample(&mut self, slow: bool) {
        self.sampler.sample(&mut self.snap);
        self.readings.sample_split(&mut self.snap);
        if slow {
            self.readings.sample_slow(&mut self.snap);
        }
    }
}

impl RequestBox {
    fn new(mtm: MainThreadMarker, request: Request) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(request);
        unsafe { msg_send![super(this), init] }
    }
}

impl Controller {
    fn detail_available(&self) -> bool {
        self.ivars().detail.as_ref().is_some_and(|p| p.is_file())
    }

    fn show_title(&self, st: &mut State) {
        let title = bar::title(&st.snap, st.style);
        if title == st.title {
            return;
        }
        if let Some(button) = self.ivars().status.button(self.mtm()) {
            // A plain title keeps the menu bar's own text color; attributed runs need one.
            if title.iter().all(|s| s.level.is_none()) {
                let text: String = title.iter().map(|s| s.text.as_str()).collect();
                button.setTitle(&NSString::from_str(&text));
            } else {
                button.setAttributedTitle(&colored(&title, button.font().as_deref()));
            }
        }
        st.title = title;
    }

    fn restart_timer(&self, secs: f64) {
        let mut st = self.ivars().state.borrow_mut();
        if let Some(old) = st.timer.take() {
            old.invalidate();
        }
        let timer = unsafe {
            NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                secs,
                self,
                sel!(tick:),
                None,
                true,
            )
        };
        timer.setTolerance(secs / 10.0);
        // Common modes include the event tracking mode that an open menu runs
        // the main loop in, so values keep updating while the menu is shown.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        st.timer = Some(timer);
    }

    fn rebuild_menu(&self, st: &mut State, rows: &[Row]) -> Vec<Retained<NSMenuItem>> {
        let mtm = self.mtm();
        let menu = &self.ivars().menu;
        menu.removeAllItems();
        rows.iter()
            .map(|row| {
                let item = match row {
                    Row::Panel => {
                        let (item, _) = st.panel.get_or_insert_with(|| {
                            let panel = bar::panel(&st.snap, &st.cpu_history);
                            let view = PanelView::new(mtm, panel, false);
                            let item = self.item("", None);
                            item.setView(Some(&view));
                            (item, view)
                        });
                        item.clone()
                    }
                    Row::LastResult(text) => {
                        let item = self.item(text, None);
                        item.setEnabled(false);
                        item
                    }
                    Row::Section(name) => {
                        NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(name), mtm)
                    }
                    Row::Process {
                        name,
                        value,
                        actions,
                        ..
                    } => {
                        let item = self.item("", None);
                        set_process_title(&item, name, value);
                        item.setSubmenu(Some(&self.actions_menu(actions)));
                        item
                    }
                    Row::StyleMenu => {
                        let item = self.item(bar::STYLE_MENU, None);
                        item.setSubmenu(Some(&self.style_menu(st.style)));
                        item
                    }
                    Row::OpenDetail => self.item(bar::OPEN_DETAIL, Some(sel!(openDetail:))),
                    Row::Quit => self.item(bar::QUIT, Some(sel!(quit:))),
                    Row::Separator => NSMenuItem::separatorItem(mtm),
                };
                menu.addItem(&item);
                item
            })
            .collect()
    }

    fn style_menu(&self, current: TitleStyle) -> Retained<NSMenu> {
        let menu = plain_menu(self.mtm());
        for (tag, style) in TitleStyle::ALL.into_iter().enumerate() {
            let item = self.item(style.label(), Some(sel!(chooseStyle:)));
            item.setTag(tag as isize);
            item.setState(if style == current {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
        }
        menu
    }

    fn actions_menu(&self, actions: &[ActionItem]) -> Retained<NSMenu> {
        let menu = plain_menu(self.mtm());
        for action in actions {
            let command = self.command_item(&action.request, &action.title);
            let item = match &action.confirm {
                None => command,
                Some(confirm) => {
                    let parent = self.item(&action.title, None);
                    let confirm_menu = plain_menu(self.mtm());
                    confirm_menu.addItem(&self.command_item(&action.request, confirm));
                    parent.setSubmenu(Some(&confirm_menu));
                    parent
                }
            };
            menu.addItem(&item);
        }
        menu
    }

    fn command_item(&self, request: &Request, title: &str) -> Retained<NSMenuItem> {
        let item = self.item(title, Some(sel!(perform:)));
        let value = RequestBox::new(self.mtm(), request.clone());
        unsafe { item.setRepresentedObject(Some(&value)) };
        item
    }

    fn item(&self, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                self.mtm().alloc(),
                &NSString::from_str(title),
                action,
                ns_string!(""),
            )
        };
        if action.is_some() {
            unsafe { item.setTarget(Some(self)) };
        }
        item
    }
}

/// `name<tab>value`, the value right-aligned at a tab stop in monospaced digits.
fn set_process_title(item: &NSMenuItem, name: &str, value: &str) {
    let plain = NSString::from_str(&format!("{name}\t{value}"));
    if item.title() == plain {
        return;
    }
    let size = NSFont::menuFontOfSize(0.0).pointSize();
    let style = NSMutableParagraphStyle::new();
    let tab = unsafe {
        NSTextTab::initWithTextAlignment_location_options(
            NSTextTab::alloc(),
            NSTextAlignment::Right,
            VALUE_TAB,
            &NSDictionary::new(),
        )
    };
    style.setTabStops(Some(&NSArray::from_retained_slice(&[tab])));
    let title = NSMutableAttributedString::new();
    let runs = [
        (format!("{name}\t"), NSFont::menuFontOfSize(size)),
        (
            value.to_string(),
            NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular }),
        ),
    ];
    for (text, font) in runs {
        let keys = [unsafe { NSFontAttributeName }, unsafe {
            NSParagraphStyleAttributeName
        }];
        let values: [&AnyObject; 2] = [&font, &style];
        let attrs = NSDictionary::from_slices(&keys, &values);
        let run = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(&text),
                Some(&attrs),
            )
        };
        title.appendAttributedString(&run);
    }
    item.setTitle(&plain);
    item.setAttributedTitle(Some(&title));
}

fn style_key() -> &'static NSString {
    ns_string!("titleStyle")
}

/// System colors resolve against the menu bar's light or dark appearance when drawn.
fn color(level: Option<Level>) -> Retained<NSColor> {
    match level {
        Some(Level::Normal) => NSColor::systemGreenColor(),
        Some(Level::Elevated) => NSColor::systemOrangeColor(),
        Some(Level::High) => NSColor::systemRedColor(),
        None => NSColor::labelColor(),
    }
}

fn colored(segments: &[Segment], font: Option<&NSFont>) -> Retained<NSMutableAttributedString> {
    let out = NSMutableAttributedString::new();
    for segment in segments {
        let color = color(segment.level);
        let mut keys = vec![unsafe { NSForegroundColorAttributeName }];
        let mut values: Vec<&AnyObject> = vec![&color];
        // An attributed title ignores the button's font, so each run carries it.
        if let Some(font) = font {
            keys.push(unsafe { NSFontAttributeName });
            values.push(font);
        }
        let attrs = NSDictionary::from_slices(&keys, &values);
        let run = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(&segment.text),
                Some(&attrs),
            )
        };
        out.appendAttributedString(&run);
    }
    out
}

fn plain_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    menu
}

pub fn run(
    mtm: MainThreadMarker,
    mut sampler: Sampler,
    detail: Option<PathBuf>,
    fixed_style: Option<TitleStyle>,
) {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = status.button(mtm) {
        let size = NSFont::menuBarFontOfSize(0.0).pointSize();
        let font =
            NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular });
        button.setFont(Some(&font));
    }
    let menu = plain_menu(mtm);
    status.setMenu(Some(&menu));

    let defaults = match fixed_style {
        Some(_) => None,
        None => {
            NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(ns_string!(DEFAULTS)))
        }
    };
    let style = fixed_style
        .or_else(|| {
            let saved = defaults.as_ref()?.stringForKey(style_key())?;
            TitleStyle::from_key(&saved.to_string())
        })
        .unwrap_or(TitleStyle::Bars);

    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);
    let mut readings = Readings::new();
    readings.sample_split(&mut snap);
    readings.sample_slow(&mut snap);
    let controller: Retained<Controller> = {
        let this = Controller::alloc(mtm).set_ivars(Ivars {
            status,
            menu,
            detail,
            defaults,
            state: RefCell::new(State {
                sampler,
                readings,
                snap,
                cpu_history: Ring::default(),
                menu: MenuState::Closed,
                ticks: 0,
                style,
                title: Vec::new(),
                last_result: None,
                rows: Vec::new(),
                items: Vec::new(),
                panel: None,
                timer: None,
            }),
        });
        unsafe { msg_send![super(this), init] }
    };
    controller
        .ivars()
        .menu
        .setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    controller.show_title(&mut controller.ivars().state.borrow_mut());
    controller.restart_timer(CLOSED_TICK_SECS);

    app.run();
}

/// `salpi-bar --render`: samples the current values, draws the summary panel into a PNG
/// and returns. No status item, no saved style.
pub fn render(
    mtm: MainThreadMarker,
    mut sampler: Sampler,
    path: &Path,
    dark: Option<bool>,
) -> Result<(), String> {
    NSApplication::sharedApplication(mtm);
    let mut snap = Snapshot::default();
    let mut readings = Readings::new();
    let mut cpu_history = Ring::default();
    sampler.sample(&mut snap);
    readings.sample_split(&mut snap);
    readings.sample_slow(&mut snap);
    // The trend line spans 60 points; sample them 100 ms apart instead of waiting 3 minutes.
    for _ in 0..salpi::history::LEN {
        std::thread::sleep(std::time::Duration::from_millis(100));
        readings.sample_split(&mut snap);
        cpu_history.push(bar::cpu_busy(&snap).round() as u64);
    }
    sampler.sample(&mut snap);
    panel::render(mtm, bar::panel(&snap, &cpu_history), path, dark)
}
