//! Native application shell and view composition. All state remains on the UI
//! thread; collected system information arrives over a bounded channel.
use crate::actions::{self, HomeInfo, ViewId};
use crate::theme::*;
use crate::widgets::*;
use gpui::{
    div, prelude::*, px, rgb, AnyElement, App, Context, CursorStyle, FontWeight, IntoElement,
    MouseButton, Role, StatefulInteractiveElement, Window,
};
use std::sync::mpsc;
use std::time::Duration;
use thinkutils_lib::{
    battery, environment, fan_curve, mcp, monitor, performance, security, settings, sync,
    system_info,
};

mod views;

/// Session-tray callbacks travel back to the GPUI thread. No GPUI state is
/// shared with or mutated from the D-Bus thread.
#[derive(Clone)]
pub struct Track(pub(crate) mpsc::Sender<TrayAction>);
impl gpui::Global for Track {}
impl Track {
    pub fn global(cx: &mut App) {
        let (tx, rx) = mpsc::channel();
        cx.set_global(Self(tx.clone()));
        crate::desktop::set_global_track(tx);
        let receiver = std::sync::Mutex::new(Some(rx));
        cx.observe_new::<ThinkUtils>(move |_, _, cx| {
            let Some(rx) = receiver.lock().unwrap_or_else(|e| e.into_inner()).take() else {
                return;
            };
            cx.spawn(async move |this, cx| {
                let mut tick =
                    std::pin::pin!(cx.background_executor().timer(Duration::from_millis(180)));
                loop {
                    tick.as_mut().await;
                    for action in rx.try_iter() {
                        match action {
                            TrayAction::Show => {
                                cx.update(|cx| {
                                    cx.activate(true);
                                    cx.refresh_windows();
                                });
                                let _ = this.update(cx, |this, cx| {
                                    this.last_refresh = 0;
                                    cx.notify();
                                });
                                if let Ok(Some(window)) =
                                    this.update(cx, |_, cx| cx.windows().first().copied())
                                {
                                    let _ =
                                        window.update(cx, |_, window, _| window.activate_window());
                                }
                            }
                            TrayAction::Quit => {
                                cx.update(|cx| cx.quit());
                                return;
                            }
                        }
                    }
                    if this.update(cx, |_, _| {}).is_err() {
                        break;
                    }
                    tick.set(cx.background_executor().timer(Duration::from_millis(180)));
                }
            })
            .detach();
        })
        .detach();
    }
    pub fn global_weak(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }
}

#[derive(Clone, Copy)]
pub enum TrayAction {
    Show,
    Quit,
}

fn kb_window(win: &mut Window, cx: &mut App, prev: bool) {
    if prev {
        win.focus_prev(cx);
    } else {
        win.focus_next(cx);
    }
}

gpui::actions!(thinkutils, [NextTab, PreviousTab]);

pub fn bindings(cx: &mut App) {
    use gpui::KeyBinding;
    cx.bind_keys([
        KeyBinding::new("tab", NextTab, None),
        KeyBinding::new("shift-tab", PreviousTab, None),
    ]);
}

impl ThinkUtils {
    pub(crate) fn keys(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "escape" => {
                if self.permission_prompt {
                    self.permission_prompt = false;
                } else if self.about {
                    self.about = false;
                }
                cx.notify();
            }
            "tab" if event.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "down" | "up" if self.permission_prompt || self.about => {
                let forward = event.keystroke.key == "down";
                if forward {
                    window.focus_next(cx);
                } else {
                    window.focus_prev(cx);
                }
            }
            "q" if event.keystroke.modifiers.control => cx.quit(),
            "left" | "right" if event.keystroke.modifiers.alt => {
                if !self.permission_prompt && !self.about {
                    let delta = if event.keystroke.key == "left" { -1 } else { 1 };
                    if let Some(index) = ViewId::ALL.iter().position(|v| *v == self.view) {
                        let next = (index as isize + delta).rem_euclid(ViewId::ALL.len() as isize)
                            as usize;
                        self.goto(ViewId::ALL[next], window, cx);
                    }
                }
            }
            _ => {
                if event.keystroke.modifiers.alt {
                    let matched = event
                        .keystroke
                        .key
                        .chars()
                        .next()
                        .and_then(|c| c.to_digit(10))
                        .and_then(|n| ViewId::ALL.get(n as usize - 1).copied());
                    if let Some(view) = matched {
                        if !self.permission_prompt && !self.about {
                            self.goto(view, window, cx);
                        }
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub struct FieldStore {
    values: std::collections::HashMap<&'static str, String>,
    notify: std::sync::Mutex<Option<GlobalObserver>>,
    editors: std::sync::Mutex<
        std::collections::HashMap<&'static str, gpui::Entity<crate::input::NativeInput>>,
    >,
}
/// A low-overhead cross-component update target. Field edits are queued by the
/// native editor; the view's polling task applies queued edits when safe.
pub struct GlobalObserver {
    pending: std::sync::Mutex<Vec<(&'static str, String)>>,
    weak: gpui::WeakEntity<ThinkUtils>,
}
impl GlobalObserver {
    fn new(weak: gpui::WeakEntity<ThinkUtils>) -> Self {
        Self {
            pending: Default::default(),
            weak,
        }
    }
    fn update(&self, id: &'static str, value: String) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, value));
    }
    fn drain(&self, cx: &mut gpui::App) -> bool {
        let items = std::mem::take(&mut *self.pending.lock().unwrap_or_else(|e| e.into_inner()));
        if items.is_empty() {
            return false;
        }
        let _ = self.weak.update(cx, |this, _| {
            for (id, value) in items {
                this.field_changed(id, value);
            }
        });
        true
    }
}
impl gpui::Global for FieldStore {}
impl FieldStore {
    fn editor(&self, id: &'static str) -> Option<gpui::Entity<crate::input::NativeInput>> {
        self.editors.lock().ok()?.get(id).cloned()
    }

    pub fn changed(&mut self, id: &'static str, value: &str) {
        self.values.insert(id, value.to_owned());
        let receiver = self.notify.lock().ok().and_then(|mut guard| guard.take());
        if let Some(receiver) = receiver {
            let changed = self.values.get(id).cloned().unwrap_or_default();
            receiver.update(id, changed);
        }
    }
}

pub struct ThinkUtils {
    pub(crate) view: ViewId,
    pub(crate) about: bool,
    pub(crate) permission_prompt: bool,
    pub(crate) settings: settings::AppSettings,
    pub(crate) saved: settings::AppSettings,
    pub(crate) fan: fan_curve::FanController,
    pub(crate) mcp: mcp::McpState,
    pub(crate) home: HomeInfo,
    pub(crate) rights: Option<bool>,
    pub(crate) settings_error: Option<String>,
    pub(crate) scroll: gpui::ScrollHandle,
    pub(crate) field_focus: std::collections::HashMap<&'static str, gpui::FocusHandle>,
    pub(crate) field_editors:
        std::collections::HashMap<&'static str, gpui::Entity<crate::input::NativeInput>>,
    pub(crate) pending_field_focus: Option<&'static str>,
    pub(crate) focus: gpui::FocusHandle,
    pub(crate) governor: performance::CpuInfo,
    pub(crate) profile: performance::PowerProfile,
    pub(crate) turbo: Option<bool>,
    pub(crate) battery_list: Vec<battery::BatteryInfo>,
    pub(crate) thresholds: battery::BatteryThresholds,
    pub(crate) power: f32,
    pub(crate) monitor: Option<monitor::SystemMonitor>,
    pub(crate) machine: Option<system_info::SystemInfo>,
    pub(crate) report: Option<environment::SystemReport>,
    pub(crate) security: Option<security::SecurityStatus>,
    pub(crate) scan: Option<security::ScanResult>,
    pub(crate) install_logs: Option<security::InstallResponse>,
    pub(crate) scan_path: String,
    pub(crate) mcp_status: mcp::McpStatus,
    pub(crate) mcp_host: String,
    pub(crate) mcp_port: String,
    pub(crate) mcp_client: usize,
    pub(crate) sync_state: Option<sync::SyncState>,
    pub(crate) toast: Option<(String, bool)>,
    pub(crate) busy: Option<u64>,
    pub(crate) next_op: u64,
    pub(crate) last_refresh: u64,
    pub(crate) refresh_tick: u64,
    pub(crate) out_of_bounds: bool,
    pub(crate) pending_initial: bool,
}

impl ThinkUtils {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        settings: settings::AppSettings,
        settings_error: Option<String>,
        view: ViewId,
        fan: fan_curve::FanController,
        mcp: mcp::McpState,
    ) -> Self {
        cx.set_global(FieldStore::default());
        // Field callbacks execute after the view's render borrow is released. A
        // later update delivers text into the current view without reentrant update.
        let weak = cx.entity().downgrade();
        let updater = cx.spawn(async move |_, cx| {
            let rx = cx
                .background_executor()
                .timer(std::time::Duration::from_millis(30));
            rx.await;
            cx.update(|cx| {
                cx.update_global::<FieldStore, _>(|store, _| {
                    *store.notify.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(GlobalObserver::new(weak));
                });
            });
        });
        updater.detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.home.curve.error.is_some() {
                this.last_refresh = 0;
            }
            cx.notify();
        })
        .detach();
        let controller = fan.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut cur = controller.subscribe();
            while cur.changed().await.is_ok() {
                let curve = cur.borrow().clone();
                if this
                    .update(cx, |this, cx| {
                        this.home.curve = curve.clone();
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut this = Self {
            view,
            about: false,
            permission_prompt: false,
            settings_error,
            scroll: gpui::ScrollHandle::new(),
            field_focus: std::collections::HashMap::new(),
            field_editors: std::collections::HashMap::new(),
            pending_field_focus: None,
            focus: cx.focus_handle(),
            settings: settings.clone(),
            saved: settings,
            fan: fan.clone(),
            mcp,
            home: HomeInfo::default(),
            rights: None,
            governor: performance::CpuInfo {
                governor: "Loading…".into(),
                min_freq: 0,
                max_freq: 0,
                current_freq: 0,
                available_governors: vec![],
            },
            profile: performance::PowerProfile {
                current: "Loading…".into(),
                available: vec![],
            },
            turbo: None,
            battery_list: vec![],
            thresholds: battery::BatteryThresholds {
                start: 30,
                stop: 80,
            },
            power: 0.,
            monitor: None,
            machine: None,
            report: None,
            security: None,
            scan: None,
            install_logs: None,
            scan_path: String::new(),
            mcp_status: mcp::McpStatus {
                running: false,
                host: "127.0.0.1".into(),
                port: mcp::DEFAULT_MCP_PORT,
                path: mcp::MCP_PATH.into(),
            },
            mcp_host: "127.0.0.1".into(),
            mcp_port: mcp::DEFAULT_MCP_PORT.to_string(),
            mcp_client: 0,
            sync_state: None,
            toast: None,
            busy: None,
            next_op: 1,
            last_refresh: 0,
            refresh_tick: 0,
            out_of_bounds: true,
            pending_initial: false,
        };
        // Pointer events below the custom titlebar retain window focus; the
        // sidebar and modal controls are normal GPUI hitboxes.
        cx.observe_window_bounds(window, |this, _, cx| {
            this.out_of_bounds = true;
            cx.notify();
        })
        .detach();
        this.pending_initial = true;
        this.refresh_tick = 19;
        if let Some(e) = &this.settings_error {
            eprintln!("[ThinkUtils] Settings in read-only defaults: {e}");
            this.toast = Some((
                "Settings could not be read. Existing preferences were left unchanged.".into(),
                true,
            ));
        }
        cx.on_next_frame(window, |this, window, cx| this.tick(window, cx));
        let alive = cx.entity().downgrade();
        let window_handle = window.window_handle();
        cx.spawn_in(window, async move |_, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            if cx
                .update_window(window_handle, |_, window, cx| {
                    alive.update(cx, |this, cx| this.tick(window, cx))
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        let fan_on_exit = fan.clone();
        cx.on_app_quit(move |_, _| {
            let fan = fan_on_exit.clone();
            async move {
                let _ = fan.shutdown().await;
            }
        })
        .detach();
        this
    }

    pub(crate) fn change_profile(&mut self, profile: String, cx: &mut Context<Self>) {
        if !self.primary() {
            return;
        }
        let shown = profile.clone();
        self.act(
            cx,
            "Changing power profile",
            "Power profile updated",
            async move { actions::apply_profile(profile).await },
            move |this, _| {
                this.profile.current = shown;
            },
        );
    }
    pub(crate) fn change_governor(&mut self, governor: String, cx: &mut Context<Self>) {
        if !self.primary() {
            return;
        }
        let shown = governor.clone();
        self.act(
            cx,
            "Changing CPU governor",
            "CPU governor updated",
            async move { actions::apply_governor(governor).await },
            move |this, _| {
                this.governor.governor = shown;
            },
        );
    }
    pub(crate) fn change_turbo(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if !self.primary() {
            return;
        }
        self.act(
            cx,
            "Changing turbo boost",
            "Turbo boost updated",
            async move { actions::apply_turbo(enabled).await },
            move |this, _| {
                this.turbo = Some(enabled);
                this.settings.turbo_boost_enabled = enabled;
            },
        );
    }

    pub(crate) fn goto_force_refresh(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let view = self.view;
        match view {
            ViewId::Monitor => self.run(
                cx,
                "Collecting system monitor",
                actions::load_monitor,
                |this, r| match r {
                    Ok(v) => this.monitor = Some(v),
                    Err(e) => {
                        this.toast = Some((e, true));
                    }
                },
            ),
            ViewId::System => self.run(
                cx,
                "Reading hardware information",
                || async { tokio::join!(actions::load_system(), actions::load_report()) },
                |this, (s, r)| {
                    if let Ok(v) = s {
                        this.machine = Some(v);
                    }
                    if let Ok(v) = r {
                        this.report = Some(v);
                    }
                },
            ),
            ViewId::Security => {
                self.run(cx, "Checking ClamAV", actions::load_security, |this, r| {
                    this.security = Some(r.unwrap_or_else(|error| {
                        eprintln!("[ThinkUtils] {error}");
                        security::SecurityStatus {
                            clamav_installed: false,
                            clamav_running: false,
                            database_version: "N/A".into(),
                            last_update: "N/A".into(),
                            definitions_count: "N/A".into(),
                        }
                    }));
                })
            }
            ViewId::Home => self.refresh_home(cx),
            _ => {}
        }
    }

    fn refresh_home(&mut self, cx: &mut Context<Self>) {
        self.mark_refresh();
        let op = self.start(cx);
        let fan = self.fan.clone();
        let service = crate::actions::service();
        cx.spawn(async move |this, cx| {
            let home = cx
                .background_executor()
                .spawn(async move { service.block_on(actions::load_home(&fan)) })
                .await;
            this.update(cx, |this, cx| {
                let next_view = this.view;
                this.governor = performance::CpuInfo {
                    governor: home.cpu.governor.clone(),
                    min_freq: home.cpu.min_freq,
                    max_freq: home.cpu.max_freq,
                    current_freq: home.cpu.current_freq,
                    available_governors: home.cpu.available_governors.clone(),
                };
                this.profile = performance::PowerProfile {
                    current: home.profile.clone(),
                    available: this.profile.available.clone(),
                };
                this.turbo = home.turbo;
                this.thresholds = home.thresholds;
                this.rights = Some(home.rights);
                if home.monitor.is_some() {
                    this.monitor = home.monitor.clone();
                }
                if let Some(error) = &home.error {
                    this.toast = Some((error.clone(), true));
                }
                this.home = home.clone();
                this.mark_refresh();
                if this.profile.available.is_empty()
                    && !matches!(home.profile.as_str(), "" | "Unavailable" | "Loading…")
                {
                    this.profile.available = ["power-saver", "balanced", "performance"]
                        .map(String::from)
                        .to_vec();
                }
                if this.busy == Some(op) {
                    this.busy = None;
                }
                this.mark_refresh();
                if next_view != ViewId::Home && this.busy.is_none() {
                    this.pending_initial = true;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn mark_refresh(&mut self) {
        self.last_refresh = self.refresh_tick;
    }

    fn start(&mut self, cx: &mut Context<Self>) -> u64 {
        let id = self.next_op;
        self.busy = Some(id);
        self.next_op = self.next_op.wrapping_add(1);
        // Expire stale busy state if a synchronous service can't complete. This
        // only ends a busy state; a late completion still checks its operation id.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(45))
                .await;
            this.update(cx, |this, cx| {
                if this.busy == Some(id) {
                    this.busy = None;
                    this.toast = Some((
                        "The operation took too long. Check its state and try again.".into(),
                        true,
                    ));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
        id
    }

    fn goto(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        self.view = view;
        self.pending_initial = true;
        self.toast = None;
        self.last_refresh = self.refresh_tick;
        if self.busy.is_none() {
            self.refresh(view, window, cx);
        }
        cx.notify();
    }

    pub(crate) fn refresh(&mut self, view: ViewId, _window: &mut Window, cx: &mut Context<Self>) {
        match view {
            ViewId::Home => self.refresh_home(cx),
            ViewId::Fan => self.run(
                cx,
                "Loading sensors",
                actions::load_sensors,
                |this, r| match r {
                    Ok(s) => {
                        this.home.sensors = s;
                        this.home.error = None;
                    }
                    Err(e) => {
                        this.home.error = Some(e.clone());
                        this.toast = Some((e, true));
                    }
                },
            ),
            ViewId::Battery => self.run(
                cx,
                "Loading battery",
                || async {
                    tokio::join!(
                        actions::load_battery(),
                        actions::load_thresholds(),
                        actions::load_power()
                    )
                },
                |this, (b, t, p)| {
                    if let Ok(v) = b {
                        this.battery_list = v;
                    }
                    if let Ok(v) = t {
                        this.thresholds = v;
                    }
                    if let Ok(v) = p {
                        this.power = v;
                    }
                },
            ),
            ViewId::Performance => self.run(
                cx,
                "Loading CPU settings",
                || async {
                    tokio::join!(
                        actions::load_governor(),
                        actions::load_profile(),
                        actions::load_turbo()
                    )
                },
                |this, (g, p, t)| {
                    this.governor = g;
                    this.profile = p;
                    this.turbo = t;
                },
            ),
            ViewId::Monitor => self.run(
                cx,
                "Collecting system monitor",
                actions::load_monitor,
                |this, r| {
                    if let Ok(v) = r {
                        this.monitor = Some(v);
                    } else if let Err(e) = r {
                        this.toast = Some((e, true));
                    }
                },
            ),
            ViewId::System => self.run(
                cx,
                "Reading hardware information",
                || async { tokio::join!(actions::load_system(), actions::load_report()) },
                |this, (s, r)| {
                    if let Ok(v) = s {
                        this.machine = Some(v);
                    }
                    if let Ok(v) = r {
                        this.report = Some(v);
                    }
                },
            ),
            ViewId::Security => {
                self.run(cx, "Checking ClamAV", actions::load_security, |this, r| {
                    let result = r.unwrap_or_else(|error| {
                        eprintln!("[ThinkUtils] {error}");
                        security::SecurityStatus {
                            clamav_installed: false,
                            clamav_running: false,
                            database_version: "N/A".into(),
                            last_update: "N/A".into(),
                            definitions_count: "N/A".into(),
                        }
                    });
                    this.security = Some(result);
                })
            }
            ViewId::Mcp => {
                let state = self.mcp.clone();
                self.run(
                    cx,
                    "Checking MCP server",
                    move || async move { actions::load_mcp(&state).await },
                    |this, r| this.mcp_status = r,
                );
            }
            ViewId::Sync => self.run(
                cx,
                "Checking cloud sync",
                actions::sync_status,
                |this, r| {
                    if let Ok(v) = r {
                        this.sync_state = Some(v);
                    } else {
                        this.sync_state = Some(sync::SyncState::default());
                    }
                },
            ),
        }
    }

    fn run<T, Fut, F, A>(
        &mut self,
        cx: &mut Context<Self>,
        pending: &'static str,
        future: F,
        apply: A,
    ) where
        T: Send + 'static,
        Fut: std::future::Future<Output = T> + Send + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        A: FnOnce(&mut Self, T) + 'static,
    {
        self.mark_refresh();
        let _op = self.start(cx);
        let service = crate::actions::service();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { service.block_on(future()) })
                .await;
            if this
                .update(cx, |this, cx| {
                    if this.busy.is_some() {
                        this.busy = None;
                        apply(this, result);
                        this.mark_refresh();
                    }
                    cx.notify();
                })
                .is_err()
            {
                eprintln!("[ThinkUtils] view closed while {pending}");
            }
        })
        .detach();
    }

    pub(crate) fn act<T, Fut, A>(
        &mut self,
        cx: &mut Context<Self>,
        pending: &'static str,
        done: &'static str,
        future: Fut,
        apply: A,
    ) where
        T: Send + 'static,
        Fut: std::future::Future<Output = Result<T, String>> + Send + 'static,
        A: FnOnce(&mut Self, T) + 'static,
    {
        if self.busy.is_some() {
            return;
        }
        self.mark_refresh();
        let op = self.start(cx);
        self.toast = Some((pending.into(), false));
        let service = crate::actions::service();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { service.block_on(future) })
                .await;
            this.update(cx, |this, cx| {
                if this.busy == Some(op) {
                    this.busy = None;
                    this.toast = Some(match result {
                        Ok(value) => {
                            apply(this, value);
                            (done.to_string(), false)
                        }
                        Err(e) => (e, true),
                    });
                    this.last_refresh = 0;
                    this.mark_refresh();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields = cx.update_global::<FieldStore, _>(|store, _| {
            // A queued text edit is posted to an idle callback. Only after an
            // actual update is safe can the view read it, avoiding a reentrant borrow.
            store.notify.lock().ok().and_then(|mut g| g.take())
        });
        if let Some(fields) = fields {
            if fields.drain(cx) {
                cx.notify();
            }
            cx.update_global::<FieldStore, _>(|store, _| {
                if let Ok(mut g) = store.notify.lock() {
                    *g = Some(fields);
                }
            });
        }
        if self.out_of_bounds {
            self.out_of_bounds = false;
            self.scroll.scroll_to_top_of_item(0);
        }
        self.refresh_tick = self.refresh_tick.wrapping_add(1);
        if self.refresh_tick.is_multiple_of(60) {
            self.toast = None;
        }
        if self.about || self.permission_prompt {
            return;
        }
        let interval = if self.view == ViewId::Monitor { 40 } else { 20 };
        if self.view.needs_poll() {
            if !self.refresh_tick.is_multiple_of(interval) || self.refresh_tick == self.last_refresh
            {
                return;
            }
        } else {
            if !self.pending_initial {
                return;
            }
            if self.refresh_tick < 19 {
                return;
            }
        }
        if self.busy.is_some() {
            return;
        }
        if !self.view.needs_poll() {
            self.pending_initial = false;
        }
        self.refresh(self.view, window, cx);
    }

    pub(crate) fn click(
        &mut self,
        point: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = window.bounds();
        let origin = viewport.origin;
        let point = point - origin;
        let x = point.x / window.scale_factor();
        let y = point.y / window.scale_factor();
        if self.permission_prompt || self.about {
            return;
        }
        if y < px(36.) {
            if x > px(1012.) && x < px(1058.) {
                window.minimize_window();
            } else if x > px(1058.) && x < px(1103.) {
                window.zoom_window();
            } else if x >= px(1103.) {
                cx.quit();
            }
            return;
        }
        if x < px(88.) && y > px(88.) && y < px(486.) {
            let i = ((y - px(88.)) / px(56.)) as usize;
            if let Some(view) = ViewId::ALL.get(i) {
                self.goto(*view, window, cx);
            }
            return;
        }
        if x < px(88.) && y > px(822.) {
            self.about = true;
            cx.notify();
            return;
        }
        if self.view == ViewId::Mcp && self.focus_field(x, y, window, cx) {
            return;
        }
        if self.view == ViewId::Mcp
            && x >= px(927.)
            && x < px(1041.)
            && y >= px(123.)
            && y < px(177.)
        {
            // same command as the native control; used only as a pre-render
            // touch fallback when GPUI's click listener did not dispatch.
            let state = self.mcp.clone();
            if self.mcp_status.running {
                self.act(
                    cx,
                    "Stopping MCP server",
                    "MCP server stopped",
                    async move { actions::stop_mcp(&state).await },
                    |_, _| {},
                );
            } else if let Ok(port) = self.mcp_port.parse::<u16>() {
                let host = self.mcp_host.trim().to_string();
                self.act(
                    cx,
                    "Starting MCP server",
                    "MCP server started",
                    async move { actions::start_mcp(&state, host, port).await },
                    |_, _| {},
                );
            } else {
                self.toast = Some(("Enter a port between 1 and 65535.".into(), true));
                cx.notify();
            }
            return;
        }
        if self.view == ViewId::Security && self.focus_field(x, y, window, cx) {
            return;
        }
        let (_, page_y) = (x - px(88.), y - px(36.));
        if self.view == ViewId::Home {
            if !self.home.rights {
                return;
            }
            let off = self.scroll.offset();
            let rx = point.x + off.x;
            let ry = point.y + off.y;
            // These controls are the fixed Home dashboard hit targets. Positions
            // below the scroll viewport are ignored just as visible pixels are.
            if ry < px(100.) || page_y > px(580.) || x > px(1130.) {
                return;
            }
            if rx > px(140.) && ry > px(116.) && ry < px(185.) {
                let i = (((rx - px(140.)) / px(510.)).max(0.) as usize).min(2);
                self.toast = Some((
                    format!(
                        "Card {}: {} ({})",
                        i + 1,
                        ["CPU", "Memory", "Disk"][i],
                        ["Governor", "Memory usage", "Disk usage"][i]
                    ),
                    false,
                ));
                cx.notify();
            } else if rx > px(647.) && ry > px(117.) && ry < px(171.) && y < px(590.) {
                let prof = match rx.as_f32() {
                    v if v < 660. => "power-saver",
                    v if v < 760. => "balanced",
                    _ => "performance",
                };
                self.change_profile(prof.into(), cx);
            } else if rx > px(590.) && ry > px(202.) && ry < px(268.) {
                let gov = if rx.as_f32() < 712. {
                    "powersave"
                } else {
                    "performance"
                };
                self.change_governor(gov.into(), cx);
            } else if rx > px(590.) && ry > px(302.) && ry < px(344.) {
                if let Some(t) = self.home.turbo {
                    self.change_turbo(!t, cx);
                }
            } else if rx > px(140.) && ry > px(410.) && ry < px(470.) {
                self.permission_prompt = true;
                cx.notify();
            } else if rx > px(140.) && ry > px(465.) && ry < px(532.) {
                let i = ((rx - px(140.)) / px(92.)).max(0.) as usize;
                self.change_profile(
                    ["power-saver", "balanced", "performance"][i.min(2)].into(),
                    cx,
                );
            } else if rx > px(645.) && ry > px(423.) && ry < px(478.) {
                let n = ((rx - px(648.)) / px(54.)).max(0.) as usize;
                let level = n.min(7) as u8;
                self.settings.fan_level = level;
                self.save(cx);
                if self.settings.fan_mode == fan_curve::FanMode::Manual {
                    self.change_fan(fan_curve::FanMode::Manual, cx);
                }
            }
            window.refresh();
        }
    }

    fn focus_field(
        &mut self,
        x: gpui::Pixels,
        y: gpui::Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let id = if self.view == ViewId::Mcp {
            if !self.primary() || self.mcp_status.running || y < px(133.) || y > px(207.) {
                return false;
            }
            if x >= px(365.) && x < px(650.) {
                Some("mcp-host")
            } else if x >= px(707.) && x < px(860.) {
                Some("mcp-port")
            } else {
                None
            }
        } else if self.view == ViewId::Security {
            if !self.primary() || y < px(305.) || y > px(470.) || x < px(114.) || x >= px(539.) {
                return false;
            }
            Some("scan-input")
        } else {
            None
        };
        let Some(id) = id else {
            return false;
        };
        if let Some(handle) = self.field_focus.get(id) {
            let handle = handle.clone();
            window.focus(&handle, cx);
            window.refresh();
            return true;
        }
        self.pending_field_focus = Some(id);
        true
    }

    fn install_text_entries(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.pending_field_focus.take() else {
            return;
        };
        let (placeholder, text, enabled) = match id {
            "mcp-host" => (
                "127.0.0.1".into(),
                self.mcp_host.clone(),
                self.primary() && !self.mcp_status.running,
            ),
            "mcp-port" => (
                "8779".into(),
                self.mcp_port.clone(),
                self.primary() && !self.mcp_status.running,
            ),
            "scan-input" => (
                "A file or directory path".into(),
                self.scan_path.clone(),
                self.primary(),
            ),
            _ => return,
        };
        let input = cx.new(|cx| Self::text_editor(cx, id, placeholder, &text, enabled));
        input.update(cx, |input, cx| input.commit(cx));
        let handle = input.read(cx).focus();
        cx.update_global::<FieldStore, _>(|store, _| {
            store
                .editors
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id, input.clone());
        });
        self.field_editors.insert(id, input);
        self.field_focus.insert(id, handle);
        window.focus(self.field_focus.get(id).unwrap(), cx);
        cx.notify();
    }

    fn text_editor(
        cx: &mut Context<crate::input::NativeInput>,
        id: &'static str,
        placeholder: gpui::SharedString,
        text: &str,
        enabled: bool,
    ) -> crate::input::NativeInput {
        crate::input::NativeInput::new(
            cx,
            id,
            placeholder,
            text,
            enabled,
            std::sync::Arc::new(move |cx, entered| {
                cx.global_mut::<FieldStore>().changed(id, entered);
            }),
        )
    }

    fn field_changed(&mut self, id: &'static str, value: String) {
        match id {
            "mcp-host" => self.mcp_host = value,
            "mcp-port" => self.mcp_port = value,
            "scan-input" => self.scan_path = value,
            _ => {}
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.settings_error.is_some() {
            self.toast = Some((
                "Existing settings could not be read. Repair the settings file before saving."
                    .into(),
                true,
            ));
            cx.notify();
            return;
        }
        let updated = self.settings.clone();
        let saving = updated.clone();
        let previous = self.saved.clone();
        self.saved = updated.clone();
        // Persistence is serialized outside paint; an older save cannot undo a
        // newer edit because each job captures its complete snapshot.
        let service = crate::actions::service();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { service.block_on(actions::save_preferences(&saving)) })
                .await;
            if let Err(e) = result {
                this.update(cx, |this, cx| {
                    if this.saved == updated {
                        this.saved = previous;
                    }
                    this.toast = Some((e, true));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn change_fan(&mut self, mode: fan_curve::FanMode, cx: &mut Context<Self>) {
        let level = self.settings.fan_level;
        let points = self.settings.fan_curve_points.clone();
        if self.busy.is_some() {
            return;
        }
        let controller = self.fan.clone();
        let settings = self.settings.clone();
        let toast = match mode {
            fan_curve::FanMode::Auto => "Switching to automatic cooling",
            fan_curve::FanMode::Full => "Setting maximum cooling",
            fan_curve::FanMode::Manual => "Applying manual speed",
            fan_curve::FanMode::Curve => "Starting thermal curve",
        };
        self.act(
            cx,
            toast,
            "Cooling mode updated",
            async move {
                let outcome = actions::apply_fan(&controller, mode, level, points.clone()).await?;
                let mut updated = settings;
                if outcome.is_empty() {
                    return Err("Fan controller returned no status.".into());
                }
                if mode == fan_curve::FanMode::Curve {
                    updated.fan_curve_points = points;
                }
                updated.fan_mode = mode;
                actions::save_preferences(&updated).await?;
                Ok((format!("{toast}: {}", updated.fan_mode.as_str()), updated))
            },
            |this, (text, updated)| {
                this.toast = Some((text, false));
                this.settings = updated.clone();
                this.saved = updated;
            },
        );
    }

    fn render_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rect = window.bounds();
        let width: f32 = rect.size.width.into();
        let compact = width / window.scale_factor() < 850.0;
        let view = self.view;
        self.install_text_entries(window, cx);
        let content = match view {
            ViewId::Home => {
                let _ = rect;
                self.home_view((width / window.scale_factor() - 88. - 56.).max(220.), cx)
            }
            ViewId::Fan => self.fan_view(compact, cx),
            ViewId::Battery => self.battery_view(compact, cx),
            ViewId::Performance => self.performance_view(compact, cx),
            ViewId::Monitor => self.monitor_view(compact, cx),
            ViewId::System => self.system_view(compact, cx),
            ViewId::Security => self.security_view(compact, cx),
            ViewId::Mcp => self.mcp_view(compact, cx),
            ViewId::Sync => self.sync_view(cx),
        };
        let busy = self.busy.is_some();
        let toast = self.toast.as_ref().map(|(s, e)| toast_view(s, *e));
        let titlebar = div()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(rgb(BORDER))
            .bg(rgb(SIDEBAR))
            .child(
                div()
                    .pl(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("logo", ACCENT, 20.))
                    .child(
                        label(
                            format!(
                                "ThinkUtils · {}",
                                self.machine
                                    .as_ref()
                                    .map(|s| s.hostname.as_str())
                                    .unwrap_or("ThinkPad")
                            ),
                            13.,
                            TEXT,
                        )
                        .font(font(13., FontWeight::SEMIBOLD)),
                    )
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_move();
                    }),
            )
            .child(div().flex().h_full().children([
                window_button("minimize", "min", "Minimize ThinkUtils", |w, _| {
                    w.minimize_window()
                }),
                window_button("maximize", "max", "Toggle window size", |w, _| {
                    w.zoom_window()
                }),
                window_button("close", "close", "Close ThinkUtils", |_, cx| cx.quit()),
            ]));
        let scaled_width = width / window.scale_factor();
        let content_width = (scaled_width - if compact { 76. } else { 88. } - 56.).max(220.);
        let content = match view {
            ViewId::Home => self.home_view(content_width, cx),
            _ => content,
        };
        let click_width = width;
        let _ = click_width;
        gpui::InteractiveElement::id(div(), "window-surface")
            .size_full()
            .bg(rgb(INK))
            .text_color(rgb(TEXT))
            .font(font(14., FontWeight::NORMAL))
            .flex()
            .flex_col()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::keys))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(
                    |this: &mut ThinkUtils,
                     event: &gpui::MouseDownEvent,
                     window: &mut Window,
                     cx: &mut Context<ThinkUtils>| {
                        this.click(event.position, window, cx);
                    },
                ),
            )
            .on_action(|_: &NextTab, window, cx| kb_window(window, cx, false))
            .on_action(|_: &PreviousTab, window, cx| kb_window(window, cx, true))
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(self.sidebar(compact, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_none()
                                    .bg(rgb(HEADER))
                                    .border_b_1()
                                    .border_color(rgb(BORDER))
                                    .px(if compact { px(23.) } else { px(40.) })
                                    .py(px(26.))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(heading(view.title(), 28.))
                                            .child(label(view.subtitle(), 14., MUTED)),
                                    )
                                    .child(badge(
                                        if busy { "Updating…" } else { "Active" },
                                        if busy { WARN } else { OK },
                                    )),
                            )
                            .child(
                                gpui::InteractiveElement::id(div(), "content")
                                    .track_scroll(&self.scroll)
                                    .flex_1()
                                    .min_h(px(0.))
                                    .w_full()
                                    .overflow_y_scroll()
                                    .scrollbar_width(px(8.))
                                    .p(px(28.))
                                    .child(content),
                            )
                            .children(toast)
                            .child(div().h(px(28.)).flex_none()),
                    ),
            )
            .children(self.about.then(|| self.about_view(cx)))
            .children(self.permission_prompt.then(|| self.permission_view(cx)))
            .into_any_element()
    }
}

fn window_button(
    id: &'static str,
    ic: &'static str,
    name: &'static str,
    f: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    gpui::InteractiveElement::id(div(), id)
        .role(Role::Button)
        .aria_label(name)
        .w(px(45.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .focusable()
        .tab_stop(true)
        .hover(|s| s.bg(rgb(RAISED)))
        .cursor(CursorStyle::PointingHand)
        .focus_visible(focus_ring)
        .child(icon(ic, TEXT, 18.))
        .on_click(move |_, w, cx| f(w, cx))
        .into_any_element()
}

impl ThinkUtils {
    fn sidebar(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(px(if compact { 76. } else { 88. }))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .mt(px(28.))
                    .mb(px(23.))
                    .size(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(rgb(RAISED))
                    .child(icon("logo", ACCENT, 26.)),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .children(ViewId::ALL.map(|view| {
                        let selected = view == self.view;
                        gpui::InteractiveElement::id(div(), format!("nav-{}", view.title()))
                            .role(Role::Button)
                            .aria_label(view.title())
                            .aria_selected(selected)
                            .focusable()
                            .tab_stop(true)
                            .size(px(48.))
                            .rounded(px(10.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(if selected { ACCENT_SOFT } else { SIDEBAR }))
                            .text_color(rgb(if selected { ACCENT } else { MUTED }))
                            .hover(|s| {
                                s.bg(rgb(if selected { ACCENT_SOFT } else { RAISED }))
                                    .text_color(rgb(TEXT))
                            })
                            .cursor(CursorStyle::PointingHand)
                            .child(icon(
                                view.icon(),
                                if selected { ACCENT } else { MUTED },
                                22.,
                            ))
                            .focus_visible(focus_ring)
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.goto(view, window, cx)),
                            )
                            .into_any_element()
                    })),
            )
            .child(div().flex_1())
            .child(
                gpui::InteractiveElement::id(div(), "about-button")
                    .role(Role::Button)
                    .aria_label("About ThinkUtils")
                    .size(px(48.))
                    .mb(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(focus_ring)
                    .rounded(px(10.))
                    .text_color(rgb(MUTED))
                    .hover(|s| s.bg(rgb(RAISED)).text_color(rgb(TEXT)))
                    .cursor(CursorStyle::PointingHand)
                    .child(icon("info", MUTED, 20.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.about = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

impl Render for ThinkUtils {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_shell(window, cx)
    }
}
