use crate::{
    hotkeys::{self, Action, Hotkeys},
    platform::{
        self,
        desktop::{Desktop, DesktopManager, History, Snapshot},
        recovery::{DesktopConnection, RetryTimer},
        wide,
    },
    settings::Settings,
    ui,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicIsize, Ordering},
};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{Accessibility::*, Controls::*, HiDpi::*, WindowsAndMessaging::*},
};
thread_local! { static PENDING: RefCell<Vec<(u32,usize,isize)>> = const { RefCell::new(Vec::new()) }; }
static HOST: AtomicIsize = AtomicIsize::new(0);
const FOCUS: u32 = 0x8002;
const CONNECTION_RETRY: usize = 7;
const TRAY_RETRY: usize = 8;
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
struct Hook(HWINEVENTHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            UnhookWinEvent(self.0);
        }
    }
}
enum ApplyError {
    ShortcutConflict(String),
    Other(String),
}
impl From<String> for ApplyError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}
struct App {
    settings: Settings,
    connection: DesktopConnection,
    snapshot: Snapshot,
    history: History,
    hotkeys: Hotkeys,
    tray: ui::tray::Tray,
    status: ui::overlay::Overlays,
    overlay: ui::overlay::Overlays,
    settings_process: Option<ui::settings_process::SettingsProcess>,
    hwnd: HWND,
    taskbar: u32,
    focused: HashMap<u128, HWND>,
    tray_retry: RetryTimer,
}
impl App {
    fn refresh(&mut self) -> Result<(), String> {
        let connected = self.connection.manager().is_some();
        let next = match self.connection.snapshot() {
            Ok(next) => next,
            Err(error) => {
                self.update_ui();
                return Err(error);
            }
        };
        // Recovery isn't a user desktop switch: don't steal focus or show a
        // switching notification just because Explorer recreated its desktops.
        let switched = connected && next.active().id != self.snapshot.active().id;
        let changed = !connected
            || switched
            || next.desktops != self.snapshot.desktops
            || next.current != self.snapshot.current;
        self.history.record(&next);
        self.focused
            .retain(|id, _| next.desktops.iter().any(|d| d.id == *id));
        self.snapshot = next;
        if changed {
            self.update_ui();
            if switched {
                if self.settings.bool("feature.showDesktopSwitchOverlay") {
                    self.overlay.show(
                        &self.settings,
                        &self.snapshot.active().name,
                        false,
                        Some(
                            self.settings
                                .int("feature.showDesktopSwitchOverlay.duration")
                                as u32,
                        ),
                    );
                }
                if self.settings.bool("feature.restorePreviousWindowFocus") {
                    if let Some(h) = self.focused.get(&self.snapshot.active().id) {
                        unsafe {
                            if IsWindow(*h) != 0
                                && self.connection.manager().is_some_and(|m| {
                                    m.window_desktop(*h).ok() == Some(self.snapshot.active().id)
                                })
                            {
                                SetForegroundWindow(*h);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn update_ui(&mut self) {
        let connected = self.connection.manager().is_some();
        if !connected || !self.settings.bool("feature.showDesktopSwitchOverlay") {
            self.overlay.clear();
        }
        self.update_tray();
        if connected && self.settings.bool("feature.showDesktopStatusOverlay") {
            self.status
                .show(&self.settings, &self.snapshot.active().name, true, None);
        } else {
            self.status.clear();
        }
    }
    fn update_tray(&mut self) {
        if self.tray.update(
            &self.settings,
            &self.snapshot,
            self.connection.manager().is_some(),
        ) {
            self.tray_retry.reset();
        } else {
            self.tray_retry.failed();
        }
    }
    fn reconnect(&mut self) {
        self.connection.restart();
        self.tray_retry.reset();
        // Restore Settings/Retry/Exit access before making any COM calls.
        self.update_ui();
        let _ = self.refresh();
    }
    fn execute(&mut self, action: Action) {
        if self.refresh().is_err() {
            return;
        }
        let i = self.snapshot.current;
        let target = match action {
            Action::Desktop(n) => Some(n),
            Action::Forward => (i + 1 < self.snapshot.desktops.len()).then_some(i + 1),
            Action::Backward => i.checked_sub(1),
            Action::Previous => self.history.previous(&self.snapshot),
        };
        let Some(n) = target else {
            return;
        };
        let result = self
            .connection
            .manager()
            .ok_or(crate::i18n::text("desktop-connection-is-unavailable").into())
            .and_then(|m| m.switch(n));
        if let Err(e) = result {
            self.connection.failed(&e);
            self.update_ui();
            let result = match action {
                Action::Forward => platform::input::chord(&[0x11, 0x5b], 0x27),
                Action::Backward => platform::input::chord(&[0x11, 0x5b], 0x25),
                _ => Err(e),
            };
            if let Err(e) = result {
                platform::log(&e);
            }
        } else {
            let _ = self.refresh();
        }
    }
    fn open_settings(&mut self) {
        self.open_settings_page(false);
    }
    fn open_settings_page(&mut self, about: bool) {
        if self
            .settings_process
            .as_mut()
            .is_some_and(|p| p.activate(about))
        {
            return;
        }
        match ui::settings_process::SettingsProcess::open(self.hwnd, &self.settings, about) {
            Ok(child) => self.settings_process = Some(child),
            Err(e) => platform::report(&e),
        }
    }
    fn register_hotkeys(&mut self) {
        match hotkeys::bindings(&self.settings) {
            Ok(bindings) => {
                let errors = self.hotkeys.replace(bindings);
                if !errors.is_empty() {
                    platform::report(&crate::i18n::format(
                        "shortcuts-in-use",
                        &[("shortcuts", (errors.join("\n")).to_string().into())],
                    ));
                }
            }
            Err(e) => platform::report(&e),
        }
    }
    fn apply(&mut self, s: Settings, defer_refresh: bool) -> Result<(), ApplyError> {
        s.validate()?;
        let bindings = hotkeys::bindings(&s)?;
        let old = self
            .hotkeys
            .registered
            .iter()
            .map(|(_, b)| b.clone())
            .collect::<Vec<_>>();
        let errors = self.hotkeys.replace(bindings);
        if !errors.is_empty() {
            self.hotkeys.replace(old);
            return Err(ApplyError::ShortcutConflict(crate::i18n::format(
                "shortcut-conflict",
                &[("shortcuts", errors.join(", ").into())],
            )));
        }
        let startup_changed = s.bool("general.startupWithWindows")
            != self.settings.bool("general.startupWithWindows");
        let result: Result<(), String> = (|| {
            if startup_changed {
                platform::registry::startup(s.bool("general.startupWithWindows"))?;
            }
            s.save()
        })();
        if let Err(e) = result {
            self.hotkeys.replace(old);
            if startup_changed {
                let _ =
                    platform::registry::startup(self.settings.bool("general.startupWithWindows"));
            }
            return Err(e.into());
        }
        crate::i18n::configure(s.get("general.language"));
        self.settings = s;
        // WM_COPYDATA runs inside a synchronous cross-process SendMessage; calling
        // the shell's out-of-process COM API there fails with 0x8001010D.
        let hwnd = self.hwnd;
        let refresh = apply_refresh(hwnd, defer_refresh);
        if refresh {
            let _ = self.refresh();
        }
        self.update_ui();
        Ok(())
    }
    unsafe fn menu(&mut self) {
        let menu = CreatePopupMenu();
        for (id, label) in [
            (1, crate::i18n::text("settings")),
            (2, crate::i18n::text("previous-desktop")),
            (3, crate::i18n::text("next-desktop")),
            (4, crate::i18n::text("most-recent-desktop")),
            (5, crate::i18n::text("retry-connection")),
            (6, crate::i18n::text("open-configuration-folder")),
            (7, crate::i18n::text("about")),
            (8, crate::i18n::text("donate")),
            (9, crate::i18n::text("exit")),
        ] {
            AppendMenuW(menu, MF_STRING, id, wide(label).as_ptr());
        }
        let mut pt = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        PostMessageW(self.hwnd, WM_NULL, 0, 0);
        match cmd {
            1 => self.open_settings(),
            2 => self.execute(Action::Backward),
            3 => self.execute(Action::Forward),
            4 => self.execute(Action::Previous),
            5 => self.reconnect(),
            6 => {
                if let Some(p) = self.settings.path.parent() {
                    ui::open_url(self.hwnd, &p.to_string_lossy());
                }
            }
            7 => self.open_settings_page(true),
            8 => ui::open_url(
                self.hwnd,
                "https://www.paypal.com/donate/?hosted_button_id=BG5FYMAHFG9V6",
            ),
            9 => {
                PostQuitMessage(0);
            }
            _ => {}
        }
    }
}
pub fn run() -> Result<(), String> {
    let settings = Settings::load()?;
    unsafe {
        // Read-only diagnostics are useful to packaging/compatibility checks, without
        // changing startup registration or opening application windows.
        let diagnostics = settings.bool("diagnostics");
        let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if hr < 0 {
            return Err(crate::i18n::format(
                "com-init-error",
                &[("code", format!("{hr:X}").into())],
            ));
        }
        let _apartment = Apartment;
        if diagnostics {
            let manager = DesktopManager::connect()?;
            let snapshot = manager.snapshot()?;
            let text = format!(
                "{}\nCurrent: {}\nDesktops: {}\n",
                manager.profile(),
                snapshot.current + 1,
                snapshot.desktops.len()
            );
            println!("{text}");
            if !settings.get("diagnostics.output").is_empty() {
                std::fs::write(settings.get("diagnostics.output"), text)
                    .map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let mutex = platform::Handle(CreateMutexW(
            std::ptr::null(),
            0,
            wide("Local\\WindowsVirtualDesktopHelper.Rust").as_ptr(),
        ));
        if mutex.0.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if settings.bool("debug.singleInstance") && GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(
                crate::i18n::text("windows-virtual-desktop-helper-is-already-running").into(),
            );
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let controls = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&controls);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("WVDH.Host");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        // Hidden top-level window receives Explorer's broadcast TaskbarCreated.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("Windows Virtual Desktop Helper").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        if taskbar == 0 {
            let error = std::io::Error::last_os_error().to_string();
            DestroyWindow(hwnd);
            return Err(error);
        }
        let app = Box::new(RefCell::new(App {
            settings,
            connection: DesktopConnection::new(hwnd, CONNECTION_RETRY, "Desktop connection"),
            // Used only for cached icon selection before the first connection.
            // Disconnected icons show '?' and never use this for desktop actions.
            snapshot: Snapshot {
                desktops: vec![Desktop {
                    id: 0,
                    name: crate::i18n::text("desktop").into(),
                }],
                current: 0,
            },
            history: History::default(),
            hotkeys: Hotkeys::new(hwnd),
            tray: ui::tray::Tray::new(hwnd),
            status: ui::overlay::Overlays::new(),
            overlay: ui::overlay::Overlays::new(),
            settings_process: None,
            hwnd,
            taskbar,
            focused: HashMap::new(),
            tray_retry: RetryTimer::new(hwnd, TRAY_RETRY),
        }));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*app as *const RefCell<App>) as _);
        HOST.store(hwnd as isize, Ordering::Release);
        let hook = Hook(SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        ));
        let mut app_ref = app.borrow_mut();
        let app_state = &mut *app_ref;

        app_state.register_hotkeys();
        app_state.update_ui();
        let _ = app_state.refresh();
        if app_state.settings.bool("feature.showSplashScreen")
            && app_state.settings.bool("feature.showDesktopSwitchOverlay")
            && app_state.connection.manager().is_some()
        {
            app_state.overlay.show(
                &app_state.settings,
                app_state.settings.get("feature.showSplashScreen.text"),
                false,
                Some(app_state.settings.int("feature.showSplashScreen.duration") as u32),
            );
        }
        if app_state.settings.bool("settings") {
            app_state.open_settings();
        }
        if let Some(message) = app_state.settings.arguments.get("notify") {
            if app_state
                .tray
                .notify(crate::i18n::text("virtual-desktop-helper-updated"), message)
            {
                platform::log("Completion notification sent to Windows");
            } else {
                platform::log("Could not send completion notification");
            }
        }
        drop(app_ref);
        let mut message: MSG = std::mem::zeroed();
        loop {
            let ret = GetMessageW(&mut message, std::ptr::null_mut(), 0, 0);
            if ret <= 0 {
                break;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        HOST.store(0, Ordering::Release);
        drop(hook);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(app);
        DestroyWindow(hwnd);
        Ok(())
    }
}
unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let host = HOST.load(Ordering::Acquire);
    if host != 0 {
        PostMessageW(host as HWND, FOCUS, hwnd as usize, 0);
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RefCell<App>;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let Ok(mut app_ref) = (*ptr).try_borrow_mut() else {
        // Modal dialogs pump messages. Defer owned commands until the outer
        // dispatch releases its borrow; never alias mutable application state.
        if matches!(
            msg,
            0x8001..=0x8004 | WM_HOTKEY | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DISPLAYCHANGE
        ) || msg >= 0xc000
            || (msg == WM_TIMER && matches!(w, CONNECTION_RETRY | TRAY_RETRY))
        {
            PENDING.with(|p| {
                let mut pending = p.borrow_mut();
                if !pending.contains(&(msg, w, l)) {
                    pending.push((msg, w, l));
                }
            });
            return 0;
        }
        return DefWindowProcW(hwnd, msg, w, l);
    };
    let result = dispatch(&mut app_ref, hwnd, msg, w, l);
    drop(app_ref);
    let pending = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    for (msg, w, l) in pending {
        PostMessageW(hwnd, msg, w, l);
    }
    result
}
unsafe fn dispatch(app: &mut App, hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == app.taskbar {
        app.reconnect();
        return 0;
    }
    match msg {
        platform::events::DESKTOP_CHANGED => {
            if w != 0 {
                app.reconnect();
                return 0;
            }
            let _ = app.refresh();
            0
        }
        FOCUS => {
            if app.settings.bool("feature.restorePreviousWindowFocus") {
                let h = w as HWND;
                if IsWindow(h) != 0
                    && IsWindowVisible(h) != 0
                    && (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW) == 0
                {
                    let mut name = [0u16; 128];
                    GetClassNameW(h, name.as_mut_ptr(), 128);
                    let name = String::from_utf16_lossy(&name);
                    if !name.starts_with("Shell_")
                        && !name.starts_with("Progman")
                        && !name.starts_with("WorkerW")
                    {
                        if let Some(manager) = app.connection.manager() {
                            if let Ok(id) = manager.window_desktop(h) {
                                app.focused.insert(id, h);
                            }
                        }
                    }
                }
            }
            0
        }
        WM_HOTKEY => {
            let action = app
                .hotkeys
                .registered
                .iter()
                .find(|(id, _)| *id == w as i32)
                .map(|(_, b)| b.action.clone());
            if let Some(action) = action {
                app.execute(action);
            }
            0
        }
        WM_COPYDATA => {
            if l == 0 {
                return 0;
            }
            let data = &*(l as *const COPYDATASTRUCT);
            if ![
                ui::settings_process::SETTINGS_MESSAGE,
                ui::settings_process::RESET_MESSAGE,
            ]
            .contains(&data.dwData)
                || data.cbData > 1_048_576
                || (data.cbData != 0 && data.lpData.is_null())
            {
                return 0;
            }
            let bytes = if data.cbData == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
            };
            let Ok(text) = std::str::from_utf8(bytes) else {
                return 0;
            };
            let mut candidate = app.settings.clone();
            if data.dwData == ui::settings_process::RESET_MESSAGE {
                if candidate.reset(text.lines()).is_err() {
                    return 0;
                }
            } else {
                let Ok(config) = crate::settings::parse(text) else {
                    return 0;
                };
                candidate.config = config;
            }
            match app.apply(candidate, true) {
                Ok(()) => 1,
                Err(e) => match e {
                    ApplyError::ShortcutConflict(message) => {
                        platform::log(&message);
                        2
                    }
                    ApplyError::Other(message) => {
                        platform::log(&message);
                        0
                    }
                },
            }
        }
        ui::tray::MESSAGE => {
            if l as u32 == windows_sys::Win32::UI::Shell::NIN_BALLOONSHOW {
                platform::log("Windows displayed the completion notification");
            } else if l as u32 == WM_RBUTTONUP {
                app.menu();
            } else if l as u32 == WM_LBUTTONUP {
                match w {
                    3 => app.execute(Action::Backward),
                    4 => app.execute(Action::Forward),
                    1 | 2 => {
                        if app.connection.manager().is_none() {
                            app.open_settings();
                        } else if app
                            .settings
                            .bool("feature.showDesktopNumberInIconTray.clickToOpenTaskView")
                        {
                            if let Err(e) = platform::input::chord(&[0x5b], 9) {
                                platform::report(&e);
                            }
                        } else {
                            app.open_settings();
                        }
                    }
                    _ => app.open_settings(),
                }
            }
            0
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DISPLAYCHANGE => {
            app.update_ui();
            0
        }
        WM_TIMER => {
            if app.connection.retry_due(w) {
                let _ = app.refresh();
            } else if app.tray_retry.due(w) {
                app.update_tray();
            }
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if w != 0 {
                PostQuitMessage(0);
            }
            0
        }
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
fn apply_refresh(hwnd: HWND, defer: bool) -> bool {
    if defer {
        unsafe {
            PostMessageW(hwnd, platform::events::DESKTOP_CHANGED, 0, 0);
        }
        false
    } else {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn deferred_apply_posts_desktop_changed_outside_sync_sendmessage() {
        struct State {
            in_send_on_copydata: Cell<bool>,
            refresh_now_in_copydata: Cell<bool>,
            in_send_on_refresh: Cell<Option<bool>>,
        }
        unsafe extern "system" fn test_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
            if !state.is_null() {
                match msg {
                    WM_COPYDATA => {
                        (*state)
                            .in_send_on_copydata
                            .set(InSendMessageEx(std::ptr::null_mut()) != ISMEX_NOSEND);
                        (*state)
                            .refresh_now_in_copydata
                            .set(apply_refresh(hwnd, true));
                        return 1;
                    }
                    platform::events::DESKTOP_CHANGED if w == 0 && l == 0 => {
                        (*state)
                            .in_send_on_refresh
                            .set(Some(InSendMessageEx(std::ptr::null_mut()) != ISMEX_NOSEND));
                        return 0;
                    }
                    _ => {}
                }
            }
            DefWindowProcW(hwnd, msg, w, l)
        }
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = wide("WVDH.ApplyRefreshTest");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(test_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            let state = State {
                in_send_on_copydata: Cell::new(false),
                refresh_now_in_copydata: Cell::new(true),
                in_send_on_refresh: Cell::new(None),
            };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&state as *const State) as _);

            // Synchronous caller does not post DESKTOP_CHANGED.
            assert!(apply_refresh(hwnd, false));
            let mut msg: MSG = std::mem::zeroed();
            assert_eq!(PeekMessageW(&mut msg, hwnd, 0, 0, PM_NOREMOVE), 0);

            // Send WM_COPYDATA synchronously from another thread just like Settings.
            let target = hwnd as usize;
            let sender = std::thread::spawn(move || {
                let data = COPYDATASTRUCT {
                    dwData: ui::settings_process::SETTINGS_MESSAGE,
                    cbData: 0,
                    lpData: std::ptr::null_mut(),
                };
                let mut reply = 0;
                let sent = SendMessageTimeoutW(
                    target as HWND,
                    WM_COPYDATA,
                    0,
                    (&data as *const COPYDATASTRUCT) as isize,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    5000,
                    &mut reply,
                );
                assert_ne!(sent, 0);
                assert_eq!(reply, 1);
            });

            // Pump messages until the sender thread completes and the posted refresh runs.
            let start = std::time::Instant::now();
            while (!sender.is_finished() || state.in_send_on_refresh.get().is_none())
                && start.elapsed() < std::time::Duration::from_secs(5)
            {
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !sender.is_finished() || state.in_send_on_refresh.get().is_none() {
                    MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 10, QS_ALLINPUT);
                }
            }
            sender.join().unwrap();

            assert!(state.in_send_on_copydata.get());
            assert!(!state.refresh_now_in_copydata.get());
            assert_eq!(state.in_send_on_refresh.get(), Some(false));

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
        }
    }
}
