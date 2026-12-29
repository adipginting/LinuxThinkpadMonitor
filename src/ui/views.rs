//! The nine operator surfaces. Native text and layouts prevent system strings
//! (process names, mount points, scanner results) from becoming markup.
use super::ThinkUtils;
use crate::actions::{self, FanReadiness};
use crate::desktop;
use crate::theme::*;
use crate::widgets::*;
use gpui::{
    div, px, rgb, AnyElement, Context, CursorStyle, Div, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled,
};
use thinkutils_lib::fan_curve;

type Cx<'a> = Context<'a, ThinkUtils>;

impl ThinkUtils {
    pub(crate) fn primary(&self) -> bool {
        self.busy.is_none()
    }

    pub(super) fn home_view(&self, width: f32, cx: &mut Cx<'_>) -> AnyElement {
        let three = width >= 1000.;
        let two = width >= 686.;
        let card_width = if three { px(247.) } else { px(240.) };
        let h = &self.home;
        let temp = h
            .sensors
            .temps
            .iter()
            .find(|(k, v)| k.to_lowercase().contains("cpu") && v.contains("°C"))
            .map(|(_, v)| v.clone())
            .or_else(|| {
                h.sensors
                    .temps
                    .iter()
                    .find(|(_, v)| v.contains("°C"))
                    .map(|(_, v)| v.clone())
            })
            .unwrap_or_else(|| "—°C".into());
        let fan_speed = h
            .sensors
            .fans
            .get("Fan1")
            .cloned()
            .unwrap_or_else(|| "— RPM".into());
        let fan_mode = if h.curve.active {
            if h.curve.applied.is_some() {
                "Curve active".to_string()
            } else {
                "Curve paused".to_string()
            }
        } else {
            match self.settings.fan_mode {
                fan_curve::FanMode::Auto => "Automatic".into(),
                fan_curve::FanMode::Manual => format!("Level {}", self.settings.fan_level),
                fan_curve::FanMode::Full => "Maximum".into(),
                fan_curve::FanMode::Curve => "Curve".into(),
            }
        };
        let batt = h
            .battery
            .as_ref()
            .map(|b| format!("{}%", b.capacity))
            .unwrap_or_else(|| "—".into());
        let status = h
            .battery
            .as_ref()
            .map(|b| b.status.clone())
            .unwrap_or_else(|| "Not found".into());
        let overview = div().flex().flex_wrap().gap(px(14.)).children([
            stat(
                "CPU",
                self.home
                    .monitor
                    .as_ref()
                    .map(|m| format!("{:.1}%", m.cpu.usage_percent))
                    .unwrap_or_else(|| "—%".into()),
                &temp,
                "performance",
                INFO,
                card_width,
            ),
            stat(
                "Memory",
                format!("{:.1}%", h.memory.usage_percent),
                &format!("{:.1} GB used", h.memory.used as f64 / 1048576.),
                "system",
                0xb0a0ff,
                card_width,
            ),
            stat("Fan", fan_speed, &fan_mode, "fan", OK, card_width),
            stat("Battery", batt, &status, "battery", WARN, card_width),
        ]);
        let permission = gpui::InteractiveElement::id(div(), "permission-detail").border_1().border_color(rgb(BORDER)).rounded(px(10.)).bg(rgb(PANEL)).p(px(20.))
            .flex().flex_col().gap(px(10.)).child(
                div().flex().items_center().justify_between().child(heading("Hardware access", 16.))
                    .child(badge(if h.rights { "Ready" } else { "Setup needed" }, if h.rights { OK } else { WARN }))
            ).child(caption(&h.cap_message)).child(
                div().flex().items_center().gap(px(10.)).child(hint(
                    if h.readiness == FanReadiness::Ready { "Fan control is available. Curve mode hands control back to firmware on read or write failures." }
                    else { "Readable sensors and CPU settings remain available without a writable fan interface." }
                )).when_compat(h.readiness == FanReadiness::NeedsModuleParam && !h.rights, |d| d.child(hint("Check the Fan Control page for the thinkpad_acpi kernel module requirement before configuring fan writes.")))
            ).when_compat(!h.rights, |r| r.child(button("permission-setup", "Set up hardware access", true, self.primary(), cx.listener(|this, _, _, cx| { this.permission_prompt = true; cx.notify(); }))));
        let profiles =
            div()
                .flex()
                .gap(px(8.))
                .children(["power-saver", "balanced", "performance"].map(|name| {
                    let title = match name {
                        "power-saver" => "Power saver",
                        "performance" => "Performance",
                        _ => "Balanced",
                    };
                    segment(name, title, h.profile == name, self.primary(), {
                        let profile = name.to_string();
                        cx.listener(move |this, _, _, cx| this.change_profile(profile.clone(), cx))
                    })
                    .into_any_element()
                }));
        let governors = div()
            .flex()
            .gap(px(8.))
            .children(["powersave", "performance"].map(|name| {
                segment(
                    if name == "powersave" {
                        "governor-powersave"
                    } else {
                        "governor-performance"
                    },
                    if name == "powersave" {
                        "Powersave"
                    } else {
                        "Performance"
                    },
                    self.governor.governor == name,
                    self.primary(),
                    {
                        let gov = name.to_string();
                        cx.listener(move |this, _, _, cx| this.change_governor(gov.clone(), cx))
                    },
                )
                .into_any_element()
            }));
        let turbo = h.turbo.unwrap_or(self.settings.turbo_boost_enabled);
        let control_width = if three {
            px(374.)
        } else if two {
            px(360.)
        } else {
            px(344.)
        };
        let power = panel()
            .w(control_width)
            .min_h(px(184.))
            .child(section_title("bolt", "Power profile", &h.profile))
            .child(caption("Balance speed, temperature and battery life."))
            .child(profiles)
            .child(hint(
                "Changing the profile may also change the CPU governor.",
            ));
        let govern = panel()
            .w(control_width)
            .min_h(px(184.))
            .child(section_title(
                "performance",
                "CPU governor",
                &self.governor.governor,
            ))
            .child(caption(
                "Powersave waits for work. Performance keeps clocks higher.",
            ))
            .child(governors)
            .child(hint(if h.cpu.max_freq > 0 {
                format!("{} – {} MHz", h.cpu.min_freq, h.cpu.max_freq)
            } else {
                "Frequency range unavailable".into()
            }));
        let boost = panel()
            .w(control_width)
            .min_h(px(152.))
            .child(section_title(
                "bolt",
                "Turbo boost",
                if h.turbo.is_some() {
                    if turbo {
                        "Enabled"
                    } else {
                        "Disabled"
                    }
                } else {
                    "Not available"
                },
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(caption("Enable CPU turbo frequencies"))
                    .child(toggle(
                        "turbo-switch",
                        h.turbo.is_some() && self.primary(),
                        turbo,
                        cx.listener(|this, _, _, cx| {
                            let enabled =
                                !this.home.turbo.unwrap_or(this.settings.turbo_boost_enabled);
                            this.change_turbo(enabled, cx);
                        }),
                    )),
            );
        let threshold = panel()
            .w(control_width)
            .min_h(px(152.))
            .child(section_title(
                "battery",
                "Battery threshold",
                &format!("{}% – {}%", self.thresholds.start, self.thresholds.stop),
            ))
            .child(caption(if h.battery.is_some() {
                "Charge limits help extend battery lifespan"
            } else {
                "No battery detected on this machine"
            }));
        let grid = div()
            .flex()
            .flex_wrap()
            .gap(px(14.))
            .child(power)
            .child(govern)
            .child(boost)
            .child(threshold);
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(heading("System overview", 21.))
            .child(overview)
            .child(heading("Quick settings", 21.))
            .child(grid)
            .child(permission)
            .children(h.error.clone().map(|e| label(e, 13., BAD)))
            .into_any_element()
    }

    pub(super) fn fan_view(&self, compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let curve = &self.home.curve;
        let mut temps: Vec<_> = self.home.sensors.temps.iter().collect();
        temps.sort_by(|a, b| a.0.cmp(b.0));
        let mut fans: Vec<_> = self.home.sensors.fans.iter().collect();
        fans.sort_by_key(|(key, _)| {
            if *key == "Fan1" {
                0
            } else if *key == "status" {
                1
            } else if *key == "level" {
                2
            } else {
                3
            }
        });
        let active = self
            .home
            .sensors
            .fans
            .get("level")
            .and_then(|s| fan_curve::FanMode::from_level(s))
            .map(|(m, _)| m)
            .unwrap_or(self.settings.fan_mode);
        let current = if curve.active {
            "CURVE"
        } else {
            match active {
                fan_curve::FanMode::Auto => "AUTO",
                fan_curve::FanMode::Manual => "MANUAL",
                fan_curve::FanMode::Full => "MAXIMUM",
                fan_curve::FanMode::Curve => "CURVE",
            }
        };
        let controls = panel()
            .w(px(440.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("Cooling control", 18.))
                    .child(badge(current, ACCENT)),
            )
            .child(div().flex().gap(px(7.)).children([
                self.fan_button("fan-auto", "Auto", fan_curve::FanMode::Auto, cx),
                self.fan_button("fan-manual", "Manual", fan_curve::FanMode::Manual, cx),
                self.fan_button("fan-curve", "Curve", fan_curve::FanMode::Curve, cx),
                self.fan_button("fan-full", "Maximum", fan_curve::FanMode::Full, cx),
            ]))
            .when_compat(active == fan_curve::FanMode::Manual, |c| {
                c.child(manual_slider(self, cx))
            })
            .when_compat(active == fan_curve::FanMode::Curve, |c| {
                c.child(curve_editor(self, cx))
            })
            .when_compat(
                active != fan_curve::FanMode::Manual && active != fan_curve::FanMode::Curve,
                |c| {
                    c.child(caption(match active {
                        fan_curve::FanMode::Auto => {
                            "Firmware chooses the fan speed as temperatures change."
                        }
                        _ => "Both fans run at full speed. Use this for sustained heavy workloads.",
                    }))
                },
            )
            .when_compat(!self.home.rights, |c| {
                c.child(button(
                    "fan-grant",
                    "Set up hardware access",
                    true,
                    self.primary(),
                    cx.listener(|this, _, _, cx| {
                        this.permission_prompt = true;
                        cx.notify();
                    }),
                ))
            })
            .when_compat(curve.active, |c| {
                c.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(label(
                            match (curve.temperature, curve.applied) {
                                (Some(t), Some(l)) if curve.error.is_none() => {
                                    format!("{t}°C → Level {l}")
                                }
                                (Some(t), None) => format!("{t}°C → Target paused, not applied"),
                                _ => "Waiting for the next temperature reading".into(),
                            },
                            13.,
                            if curve.error.is_some() { BAD } else { OK },
                        ))
                        .children(curve.error.clone().map(hint)),
                )
            });
        div()
            .flex()
            .flex_wrap()
            .gap(px(18.))
            .flex_col_if(compact)
            .child(controls)
            .child(
                panel()
                    .w(px(235.))
                    .child(heading("Temperature sensors", 18.))
                    .when_compat(temps.is_empty(), |s| {
                        s.child(empty("No temperature readings"))
                    })
                    .children(temps.into_iter().map(|(k, v)| metric(k, v))),
            )
            .child(
                panel()
                    .w(px(235.))
                    .child(heading("Fans & firmware", 18.))
                    .when_compat(fans.is_empty(), |s| s.child(empty("No fan readings")))
                    .children(fans.into_iter().map(|(k, v)| metric(k, v))),
            )
            .into_any_element()
    }

    fn fan_button(
        &self,
        id: &'static str,
        text: &'static str,
        mode: fan_curve::FanMode,
        cx: &mut Cx<'_>,
    ) -> AnyElement {
        let selected = self
            .home
            .sensors
            .fans
            .get("level")
            .and_then(|s| fan_curve::FanMode::from_level(s))
            .map(|(m, _)| m)
            .unwrap_or(self.settings.fan_mode)
            == mode;
        let enabled = self.primary() && self.home.rights; // Clicking won't unexpectedly open pkexec.
        gpui::InteractiveElement::id(div(), id)
            .role(Role::Button)
            .id(id)
            .aria_label(SharedString::from(text))
            .focusable()
            .tab_stop(true)
            .focus_visible(focus_ring)
            .flex_1()
            .h(px(36.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(if selected { ACCENT_SOFT } else { RAISED }))
            .border_1()
            .border_color(rgb(if selected { 0x8b3343 } else { BORDER }))
            .text_color(rgb(if selected { ACCENT } else { TEXT }))
            .text_size(px(12.))
            .when_compat(enabled, |e| {
                e.cursor(CursorStyle::PointingHand)
                    .hover(|s| s.bg(rgb(HOVER)))
            })
            .when_compat(!enabled, |e| e.opacity(0.45))
            .focus_visible(focus_ring)
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled {
                    this.settings.fan_mode = mode;
                    if mode != fan_curve::FanMode::Curve {
                        this.save(cx);
                    }
                    this.change_fan(mode, cx);
                }
            }))
            .child(text)
            .into_any_element()
    }

    pub(super) fn battery_view(&self, compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let cards = div()
            .flex()
            .flex_wrap()
            .gap(px(16.))
            .when_compat(self.battery_list.is_empty(), |s| {
                s.child(empty(
                    "No battery found. This view works on laptops with BAT0 or BAT1.",
                ))
            })
            .children(self.battery_list.iter().map(|b| {
                panel()
                    .w(px(460.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading(&b.name, 18.))
                            .child(badge(&b.status, OK)),
                    )
                    .child(
                        label(format!("{}%", b.capacity), 40., TEXT)
                            .font(font(40., FontWeight::BOLD)),
                    )
                    .child(meter(b.capacity.into(), OK))
                    .child(
                        div().flex().gap(px(24.)).children(
                            [
                                ("Health", format!("{}%", b.health)),
                                ("Cycles", b.cycles.to_string()),
                                ("Voltage", format!("{:.2} V", b.voltage)),
                                ("Power", format!("{:.1} W", b.power)),
                                ("Technology", b.technology.clone()),
                                ("Manufacturer", b.manufacturer.clone()),
                            ]
                            .map(|(k, v)| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(caption(k))
                                    .child(label(v, 14., TEXT))
                            }),
                        ),
                    )
            }));
        let controls = panel()
            .w(px(440.))
            .child(heading("Charge thresholds", 18.))
            .child(caption(
                "Extend battery lifespan by limiting the charge range.",
            ))
            .child(div().flex().gap(px(5.)).items_center().children([
                threshold_stepper(
                    "threshold-start",
                    "Start charging",
                    self.thresholds.start,
                    0,
                    self.thresholds.stop.saturating_sub(1),
                    self.primary(),
                    cx,
                ),
                threshold_stepper(
                    "threshold-stop",
                    "Stop charging",
                    self.thresholds.stop,
                    self.thresholds.start.saturating_add(1),
                    100,
                    self.primary(),
                    cx,
                ),
            ]))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(badge(
                        format!("{}% – {}%", self.thresholds.start, self.thresholds.stop),
                        WARN,
                    ))
                    .child(button(
                        "threshold-apply",
                        "Apply thresholds",
                        true,
                        self.primary(),
                        cx.listener(|this, _, _, cx| {
                            let start = this.thresholds.start;
                            let stop = this.thresholds.stop;
                            this.act(
                                cx,
                                "Setting charge thresholds",
                                "Battery thresholds updated",
                                async move { actions::apply_threshold(start, stop).await },
                                move |this, _| {
                                    this.settings.battery_start_threshold = start;
                                    this.settings.battery_stop_threshold = stop;
                                },
                            );
                        }),
                    )),
            )
            .child(caption(if self.power > 0. {
                format!("Current power draw: {:.1} W", self.power)
            } else {
                "Power draw is available when the battery exposes power_now.".into()
            }));
        div()
            .flex()
            .flex_wrap()
            .gap(px(18.))
            .flex_col_if(compact)
            .child(controls)
            .child(cards)
            .into_any_element()
    }

    pub(super) fn performance_view(&self, _compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let info = panel().child(heading("CPU information", 18.)).child(
            div().flex().gap(px(40.)).children(
                [
                    ("Governor", self.governor.governor.clone()),
                    (
                        "Current frequency",
                        format!("{} MHz", self.governor.current_freq),
                    ),
                    (
                        "Frequency range",
                        format!(
                            "{} – {} MHz",
                            self.governor.min_freq, self.governor.max_freq
                        ),
                    ),
                    ("Active power profile", self.profile.current.clone()),
                ]
                .map(|(k, v)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(caption(k))
                        .child(label(v, 16., TEXT))
                }),
            ),
        );
        let gov = panel()
            .child(heading("CPU governor", 18.))
            .child(caption(
                "Choose how quickly the CPU raises its clock speed.",
            ))
            .child(div().flex().gap(px(8.)).children(
                self.governor.available_governors.iter().map(|name| {
                    segment(
                        leak_id(name),
                        name.clone(),
                        self.governor.governor == *name,
                        self.primary() && name.len() <= 32,
                        {
                            let name = name.clone();
                            cx.listener(move |this, _, _, cx| {
                                this.change_governor(name.clone(), cx);
                            })
                        },
                    )
                }),
            ));
        let profile = panel()
            .child(heading("Power profile", 18.))
            .child(caption("Tune CPU, graphics and platform power together."))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .children(self.profile.available.iter().map(|name| {
                        segment(
                            leak_id(name),
                            name.clone(),
                            self.profile.current == *name,
                            self.primary(),
                            {
                                let name = name.clone();
                                cx.listener(move |this, _, _, cx| {
                                    this.change_profile(name.clone(), cx)
                                })
                            },
                        )
                    })),
            );
        let turbo = panel()
            .flex_col()
            .child(heading("Turbo boost", 18.))
            .child(caption(
                "Briefly exceed base clock under load. Disable it to reduce heat and fan noise.",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(caption(if self.turbo.is_some() {
                        if self.turbo.unwrap_or(self.settings.turbo_boost_enabled) {
                            "Enabled"
                        } else {
                            "Disabled"
                        }
                    } else {
                        "Not available"
                    }))
                    .child(toggle(
                        "performance-turbo",
                        self.turbo.is_some() && self.primary(),
                        self.turbo.unwrap_or(self.settings.turbo_boost_enabled),
                        cx.listener(|this, _, _, cx| {
                            let enabled = !this.turbo.unwrap_or(this.settings.turbo_boost_enabled);
                            this.change_turbo(enabled, cx);
                        }),
                    )),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(info)
            .child(gov)
            .child(profile)
            .child(turbo)
            .into_any_element()
    }

    pub(super) fn monitor_view(&self, compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let Some(m) = &self.monitor else {
            return div()
                .flex()
                .gap(px(12.))
                .child(button(
                    "monitor-refresh",
                    "Collect system stats",
                    true,
                    self.primary(),
                    cx.listener(|this, _, _, cx| {
                        this.last_refresh = this.refresh_tick;
                        cx.notify();
                    }),
                ))
                .into_any_element();
        };
        let cpu = panel()
            .w(px(470.))
            .child(heading("CPU", 18.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(label(format!("{:.1}%", m.cpu.usage_percent), 28., TEXT))
                    .child(caption(format!(
                        "Load {:.2} / {:.2} / {:.2}",
                        m.cpu.load_avg.one_min, m.cpu.load_avg.five_min, m.cpu.load_avg.fifteen_min
                    ))),
            )
            .child(meter(m.cpu.usage_percent, ACCENT))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(12.))
                    .children(m.cpu.cores.iter().map(|c| {
                        div()
                            .w(px(88.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(caption(format!("Core {}", c.core_id)))
                            .child(label(format!("{:.1}%", c.usage_percent), 12., TEXT))
                            .child(meter(c.usage_percent, INFO))
                            .child(hint(format!("{} MHz", c.frequency / 1000)))
                    })),
            );
        let memory = panel()
            .w(px(440.))
            .child(heading("Memory", 18.))
            .child(label(format!("{:.1}%", m.memory.usage_percent), 28., TEXT))
            .child(meter(m.memory.usage_percent, OK))
            .child(caption(format!(
                "{:.1} GB used / {:.1} GB total",
                m.memory.used as f64 / 1048576.,
                m.memory.total as f64 / 1048576.
            )))
            .child(caption(format!(
                "{:.1} GB available",
                m.memory.available as f64 / 1048576.
            )))
            .child(rule())
            .child(caption(format!(
                "Swap: {:.0} MB / {:.0} MB",
                m.memory.swap_used as f64 / 1024.,
                m.memory.swap_total as f64 / 1024.
            )));
        let disk = panel()
            .w(px(440.))
            .child(heading("Disk", 18.))
            .when_compat(m.disk.is_empty(), |p| {
                p.child(empty("No mounted filesystems reported"))
            })
            .children(m.disk.iter().map(|d| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(label(&d.mount_point, 13., TEXT))
                            .child(caption(format!("{:.1}%", d.usage_percent))),
                    )
                    .child(meter(d.usage_percent, WARN))
                    .child(hint(format!(
                        "{} · {:.1} GB used · {}",
                        d.device,
                        d.used as f64 / 1073741824.,
                        d.filesystem
                    )))
            }));
        let network = panel()
            .w(if compact { px(450.) } else { px(454.) })
            .child(heading("Network", 18.))
            .when_compat(m.network.is_empty(), |p| {
                p.child(empty("No network interfaces reported"))
            })
            .children(m.network.iter().map(|n| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(label(&n.interface, 13., TEXT))
                    .child(hint(format!(
                        "↓ {:.2} MB · ↑ {:.2} MB",
                        n.rx_bytes as f64 / 1048576.,
                        n.tx_bytes as f64 / 1048576.
                    )))
                    .child(hint(format!(
                        "RX {} packets · TX {} packets",
                        n.rx_packets, n.tx_packets
                    )))
            }));
        let processes = panel()
            .w(if compact { px(450.) } else { px(454.) })
            .child(heading("Processes", 18.))
            .child(
                div().flex().gap(px(10.)).text_color(rgb(MUTED)).children(
                    [
                        ("PID", px(46.)),
                        ("Process", px(0.)),
                        ("CPU", px(50.)),
                        ("Memory", px(68.)),
                    ]
                    .map(|(k, w)| {
                        div().w(w).children([div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(12.))
                            .child(k)])
                    }),
                ),
            )
            .when_compat(m.processes.is_empty(), |p| {
                p.child(empty("No process data"))
            })
            .children(m.processes.iter().map(|p| {
                div()
                    .flex()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .child(div().w(px(46.)).child(p.pid.to_string()))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(p.name.clone()),
                    )
                    .child(div().w(px(50.)).child(format!("{:.1}%", p.cpu_percent)))
                    .child(div().w(px(68.)).child(format!("{:.0} MB", p.memory_mb)))
            }));
        div().flex().flex_col().gap(px(16.)).child(div().flex().items_center().justify_between().child(caption("CPU and memory update every two seconds. Lower sections collect with the same snapshot."))
            .child(button("monitor-refresh", "Refresh", false, self.primary(), cx.listener(|this, _, _, cx| { this.last_refresh = this.refresh_tick; this.goto_force_refresh(cx); }))))
            .child(div().flex().flex_wrap().gap(px(16.)).flex_col_if(compact).child(cpu).child(memory).child(disk).child(network).child(processes)).into_any_element()
    }

    pub(super) fn system_view(&self, compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let values: [(&str, String); 6] = match &self.machine {
            Some(s) => [
                ("Model", s.model.clone()),
                ("CPU", s.cpu.clone()),
                ("Memory", s.memory.clone()),
                ("Hostname", s.hostname.clone()),
                ("Operating system", s.os.clone()),
                ("Kernel", s.kernel.clone()),
            ],
            None => [
                ("Model", "Loading…".into()),
                ("CPU", "Loading…".into()),
                ("Memory", "Loading…".into()),
                ("Hostname", "Loading…".into()),
                ("Operating system", "Loading…".into()),
                ("Kernel", "Loading…".into()),
            ],
        };
        let info = panel()
            .w(px(740.))
            .child(heading("Hardware & software", 18.))
            .children(values.map(|(k, v)| {
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(18.))
                    .py(px(7.))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(div().w(px(145.)).flex_none().child(caption(k)))
                    .child(label(v, 14., TEXT))
            }));
        let system = panel().w(if compact { px(450.) } else { px(510.) }).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(heading("System & setup", 18.))
                .child(button(
                    "system-refresh",
                    "Refresh",
                    false,
                    self.primary(),
                    cx.listener(|this, _, _, cx| {
                        this.last_refresh = this.refresh_tick;
                        this.goto_force_refresh(cx);
                    }),
                )),
        );
        let report = match &self.report {
            Some(r) => {
                let tools = div()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .children(r.tools.iter().map(|t| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(label(format!("{:?}", t.tool), 13., TEXT))
                                    .child(badge(
                                        if t.present {
                                            "Available"
                                        } else if t.required {
                                            "Required"
                                        } else {
                                            "Optional"
                                        },
                                        if t.present {
                                            OK
                                        } else if t.required {
                                            BAD
                                        } else {
                                            MUTED
                                        },
                                    )),
                            )
                            .child(hint(&t.enables))
                    }));
                let steps = div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(r.steps.iter().map(|s| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(label(&s.title, 14., TEXT))
                            .child(hint(&s.detail))
                            .children(
                                s.command
                                    .clone()
                                    .map(|cmd| label(cmd, 12., INFO).font(mono(12.))),
                            )
                    }));
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(hint(format!(
                            "{:?} · {:?} · {}",
                            r.package_manager,
                            r.install_channel,
                            r.polkit_version
                                .clone()
                                .unwrap_or_else(|| "polkit version unknown".into())
                        )))
                        .child(heading("Tools", 15.))
                        .child(tools)
                        .children((!r.steps.is_empty()).then_some(heading("Next steps", 15.)))
                        .children((!r.steps.is_empty()).then_some(steps)),
                )
            }
            None => None,
        };
        let system = system.child(
            report.unwrap_or_else(|| div().child(caption("Collecting environment report…"))),
        );
        div()
            .flex()
            .flex_wrap()
            .gap(px(18.))
            .flex_col_if(compact)
            .child(info)
            .child(system)
            .into_any_element()
    }

    pub(super) fn security_view(&self, compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let Some(status) = &self.security else {
            return empty("Checking ClamAV status…").into_any_element();
        };
        let head = panel()
            .w(if compact { px(470.) } else { px(535.) })
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(16.))
                    .child(section_title(
                        "security",
                        "ClamAV antivirus",
                        if status.clamav_installed {
                            if status.clamav_running {
                                "Scanner ready"
                            } else {
                                "Installed · on-demand scanning"
                            }
                        } else {
                            "Not installed"
                        },
                    ))
                    .child(div().flex().gap(px(8.)).child(button(
                        "security-refresh",
                        "Refresh",
                        false,
                        self.primary(),
                        cx.listener(|this, _, _, cx| {
                            this.last_refresh = this.refresh_tick;
                            this.goto_force_refresh(cx);
                        }),
                    ))),
            )
            .when_compat(!status.clamav_installed, |p| {
                p.child(caption(
                    "ClamAV detects trojans, viruses, malware and other malicious threats.",
                ))
                .child(button(
                    "security-install",
                    "Install with system package manager",
                    true,
                    self.primary(),
                    cx.listener(|this, _, _, cx| {
                        this.act(
                            cx,
                            "Requesting ClamAV installation…",
                            "Package manager finished",
                            async move { actions::install_security().await },
                            |this, result| {
                                if !result.success {
                                    if let Some(e) = &result.error {
                                        this.toast = Some((
                                            if let Some(s) = e.strip_prefix("MANUAL_INSTALL:") {
                                                format!(
                                                    "Install ClamAV manually: {}",
                                                    short(s, 110)
                                                )
                                            } else {
                                                e.clone()
                                            },
                                            true,
                                        ));
                                    }
                                }
                                this.install_logs = Some(result);
                                this.last_refresh = this.refresh_tick;
                            },
                        );
                    }),
                ))
            })
            .when_compat(status.clamav_installed, |p| {
                p.child(
                    div().flex().gap(px(26.)).children(
                        [
                            ("Database version", status.database_version.clone()),
                            ("Last update", status.last_update.clone()),
                            ("Virus definitions", status.definitions_count.clone()),
                        ]
                        .map(|(k, v)| {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(caption(k))
                                .child(label(v, 14., TEXT))
                        }),
                    ),
                )
                .child(button(
                    "security-update",
                    "Update virus definitions",
                    false,
                    self.primary(),
                    cx.listener(|this, _, _, cx| {
                        this.act(
                            cx,
                            "Updating virus definitions",
                            "Virus definitions updated",
                            actions::update_security(),
                            |_, _| {},
                        );
                    }),
                ))
            });
        let scan = panel()
            .w(px(390.))
            .child(heading("Scan options", 18.))
            .child(caption(
                "Quick scan checks Downloads, Documents and Desktop.",
            ))
            .child(button(
                "security-quick",
                "Quick scan",
                true,
                self.primary() && status.clamav_installed,
                cx.listener(|this, _, _, cx| {
                    this.act(
                        cx,
                        "Scanning common folders…",
                        "Scan complete",
                        actions::quick_scan(),
                        |this, r| {
                            this.scan = Some(r);
                        },
                    );
                }),
            ))
            .child(heading("Custom scan", 15.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(text_entry(
                        "scan-input",
                        "A file or directory path".into(),
                        &self.scan_path,
                        self.primary(),
                        cx,
                        |_, _, _| {},
                    ))
                    .child(button(
                        "security-browse",
                        "Browse",
                        false,
                        self.primary(),
                        cx.listener(|_, _, _, cx| {
                            let view = cx.entity().downgrade();
                            let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
                                files: true,
                                directories: true,
                                multiple: false,
                                prompt: Some("Choose what ClamAV should scan".into()),
                            });
                            cx.spawn(async move |_, cx| {
                                let result = receiver.await;
                                let this = view;
                                this.update(cx, |this, cx| match result {
                                    Ok(Ok(Some(paths))) => {
                                        if let Some(path) = paths.first() {
                                            this.scan_path = path.to_string_lossy().into();
                                        }
                                        cx.notify();
                                    }
                                    Ok(Ok(None)) => {}
                                    Ok(Err(e)) => {
                                        this.toast = Some((format!("File picker: {e}"), true));
                                        cx.notify();
                                    }
                                    Err(e) => {
                                        this.toast =
                                            Some((format!("File picker closed: {e}"), true));
                                        cx.notify();
                                    }
                                })
                                .ok();
                            })
                            .detach();
                        }),
                    ))
                    .child(button(
                        "security-scan",
                        "Scan path",
                        false,
                        self.primary() && status.clamav_installed,
                        cx.listener(|this, _, _, cx| {
                            if this.scan_path.trim().is_empty() {
                                this.toast =
                                    Some(("Enter a file or directory path first.".into(), true));
                            } else {
                                let path = this.scan_path.clone();
                                this.act(
                                    cx,
                                    "Scanning selected path…",
                                    "Scan complete",
                                    actions::scan_path(path),
                                    |this, r| {
                                        this.scan = Some(r);
                                    },
                                );
                            }
                        }),
                    )),
            );
        let results = self.scan.as_ref().map(|r| {
            panel()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(heading("Latest scan", 18.))
                        .child(badge(
                            format!("{} findings", r.infected_files),
                            if r.infected_files > 0 { BAD } else { OK },
                        )),
                )
                .child(
                    div().flex().gap(px(36.)).children(
                        [
                            ("Files scanned", r.scanned_files.to_string()),
                            ("Threats found", r.infected_files.to_string()),
                            ("Scan time", r.scan_time.clone()),
                        ]
                        .map(|(k, v)| {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(caption(k))
                                .child(label(v, 20., TEXT))
                        }),
                    ),
                )
                .when_compat(r.threats.is_empty(), |p| {
                    p.child(caption("No threats detected."))
                })
                .children(r.threats.iter().map(|t| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(label(&t.threat_name, 14., BAD))
                        .child(hint(&t.file_path))
                }))
                .child(
                    gpui::InteractiveElement::id(div(), "scan-log")
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .max_h(px(150.))
                        .overflow_y_scroll()
                        .children(r.logs.iter().map(hint)),
                )
        });
        let install_log = self
            .install_logs
            .as_ref()
            .filter(|r| !r.logs.is_empty())
            .map(|r| {
                panel().child(heading("Installation logs", 16.)).child(
                    gpui::InteractiveElement::id(div(), "install-log")
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .children(r.logs.iter().map(hint)),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.))
                    .flex_col_if(compact)
                    .child(head)
                    .child(scan),
            )
            .children(results)
            .children(install_log)
            .into_any_element()
    }

    pub(super) fn mcp_view(&self, _compact: bool, cx: &mut Cx<'_>) -> AnyElement {
        let running = self.mcp_status.running;
        let host = self.mcp_status.host.clone();
        let port = self.mcp_status.port;
        let path = self.mcp_status.path.clone();
        let url = format!("http://{host}:{port}{path}");
        let server = panel().child(heading("MCP Server", 18.)).child(caption("The Model Context Protocol server lets AI assistants monitor and control your ThinkPad: fan speed, battery, CPU, temperatures, and more."))
            .child(div().flex().items_center().gap(px(14.)).child(div().flex().flex_col().gap(px(4.)).flex_1().child(caption("Loopback host"))
                .child(text_entry("mcp-host", "127.0.0.1".into(), &self.mcp_host, !running && self.primary(), cx, |_, _, _| {})))
                .child(div().flex().flex_col().w(px(155.)).gap(px(4.)).child(caption("Port")).child(text_entry("mcp-port", "8779".into(), &self.mcp_port, !running && self.primary(), cx, |_, _, _| {}))))
            .child(div().flex().items_center().justify_between().child(div().flex().gap(px(8.)).child(badge(if running { "Running" } else { "Stopped" }, if running { OK } else { DIM })).child(caption(url.clone())))
                .child(button("mcp-toggle", if running { "Stop server" } else { "Start server" }, !running, self.primary(), cx.listener(|this, _, _, cx| {
                    let state = this.mcp.clone();
                    if this.mcp_status.running {
                        this.act(cx, "Stopping MCP server", "MCP server stopped", async move { actions::stop_mcp(&state).await }, |_, _| {});
                    } else {
                        let Ok(port) = this.mcp_port.parse::<u16>() else { this.toast = Some(("Enter a port between 1 and 65535.".into(), true)); cx.notify(); return; };
                        let host = this.mcp_host.trim().to_string();
                        this.act(cx, "Starting MCP server", "MCP server started", async move { actions::start_mcp(&state, host, port).await }, |_, _| {});
                    }
                }))));
        let tools = [
            ("get_fan_status", "Fan speed (RPM), level, status"),
            ("set_fan_speed", "Set auto, full-speed, or level 0–7"),
            ("get_cpu_temperature", "Thermal zone readings"),
            ("get_battery_info", "Status, capacity, health, thresholds"),
            (
                "set_battery_thresholds",
                "Set charge start/stop percentages",
            ),
            ("get_cpu_info", "Governor, frequency, turbo boost"),
            ("get_memory_info", "RAM usage details"),
            ("get_system_info", "Hostname, kernel, OS, CPU model"),
        ];
        let list = panel().child(heading("Available tools", 18.)).child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(12.))
                .children(tools.map(|(k, v)| {
                    div()
                        .w(px(270.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(label(k, 13., TEXT).font(mono(13.)))
                        .child(hint(v))
                })),
        );
        let clients = [
            "Claude Code",
            "Claude Desktop",
            "ChatGPT",
            "Cursor / Windsurf",
            "LM Studio",
            "Other",
        ];
        let selected = clients[self.mcp_client.min(clients.len() - 1)];
        let snippet = match selected {
            "Claude Code" => format!("claude mcp add --transport http thinkutils {url}"),
            "ChatGPT" => format!("Name: ThinkUtils\nServer URL: {url}"),
            "LM Studio" => format!("Add in the Program tab: Install → Edit mcp.json\nURL: {url}"),
            "Other" => format!("Streamable HTTP (not the retired SSE transport)\nURL: {url}"),
            _ => format!("{{\n  \"mcpServers\": {{\n    \"thinkutils\": {{\n      \"type\": \"http\",\n      \"url\": \"{url}\"\n    }}\n  }}\n}}"),
        };
        let config_note = match selected {
            "Claude Desktop" => "Add to ~/.config/Claude/claude_desktop_config.json",
            "Cursor / Windsurf" => {
                "Add to ~/.cursor/mcp.json (project) or ~/.cursor/mcp.json (global)."
            }
            "LM Studio" => "Add in the Program tab: Install → Edit mcp.json.",
            _ => "Start the MCP server above, then add it to your AI tool.",
        };
        let setup = panel()
            .child(heading("Setup instructions", 18.))
            .child(caption(config_note))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(7.))
                    .children(clients.iter().enumerate().map(|(index, name)| {
                        let selected = self.mcp_client == index;
                        gpui::InteractiveElement::id(div(), leak_id(name))
                            .role(Role::Button)
                            .aria_label(*name)
                            .aria_selected(selected)
                            .focusable()
                            .tab_stop(true)
                            .cursor(CursorStyle::PointingHand)
                            .px(px(10.))
                            .py(px(7.))
                            .rounded(px(5.))
                            .text_size(px(12.))
                            .text_color(rgb(if selected { ACCENT } else { TEXT }))
                            .bg(rgb(if selected { ACCENT_SOFT } else { RAISED }))
                            .hover(|s| s.bg(rgb(HOVER)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mcp_client = index;
                                cx.notify();
                            }))
                            .child(*name)
                    })),
            )
            .child(
                label(snippet.clone(), 12., TEXT)
                    .font(mono(12.))
                    .p(px(16.))
                    .rounded(px(6.))
                    .bg(rgb(INK)),
            )
            .child(button(
                "mcp-copy",
                "Copy client configuration",
                false,
                self.primary() && desktop::copy(&snippet),
                cx.listener(move |this, _, _, cx| {
                    let text = this.mcp_client_text();
                    let copied = desktop::copy(&text);
                    this.toast = Some((
                        if copied {
                            "Client configuration copied.".into()
                        } else {
                            "No clipboard tool available. Select the configuration text to copy it."
                                .into()
                        },
                        !copied,
                    ));
                    cx.notify();
                }),
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(server)
            .child(list)
            .child(setup)
            .into_any_element()
    }

    fn mcp_client_text(&self) -> String {
        let url = format!(
            "http://{}:{}{}",
            self.mcp_status.host, self.mcp_status.port, self.mcp_status.path
        );
        match self.mcp_client {
            0 => format!("claude mcp add --transport http thinkutils {url}"),
            1 | 3 => format!("{{\n  \"mcpServers\": {{\n    \"thinkutils\": {{\n      \"url\": \"{url}\"\n    }}\n  }}\n}}"),
            2 => format!("Name: ThinkUtils\nServer URL: {url}"),
            4 => format!("Add in the Program tab: Install → Edit mcp.json\nURL: {url}"),
            _ => format!("Transport: Streamable HTTP\nURL: {url}"),
        }
    }

    pub(super) fn sync_view(&self, cx: &mut Cx<'_>) -> AnyElement {
        let state = self.sync_state.as_ref();
        let signed_in = state.is_some_and(|s| s.is_logged_in);
        if !signed_in {
            return panel().w(px(560.)).max_w_full().items_center().child(icon("sync", ACCENT, 42.))
                .child(heading("Connect your account", 20.)).child(caption("Sign in with Google to sync your settings across devices."))
                .child(button("sync-login", "Sign in with Google", true, self.primary(), cx.listener(|this, _, _, cx| {
                    this.act(cx, "Waiting for Google login…", "Google login is open in your browser", actions::sync_login(), |this, auth| {
                        this.toast = Some(("Complete login in your browser. Return when you are signed in.".into(), false));
                        desktop::open_external(&auth.auth_url);
                    });
                }))).into_any_element();
        }
        let state = state.unwrap();
        let email = state
            .user_email
            .clone()
            .unwrap_or_else(|| "Signed in".into());
        let since = state.last_sync.clone().unwrap_or_else(|| "Never".into());
        let account = panel().w(px(620.)).max_w_full().child(div().flex().items_center().justify_between().child(heading(email, 20.)).child(badge("Connected", OK)))
            .child(caption(format!("Last synced: {since}"))).child(div().flex().flex_wrap().gap(px(8.)).child(
                button("sync-now", "Sync now", true, self.primary(), cx.listener(|this, _, _, cx| {
                    let settings = this.settings.backup();
                    this.act(cx, "Uploading settings…", "Settings synced", actions::sync_upload(settings), |_, _| {});
                }))).child(button("sync-download", "Download settings", false, self.primary(), cx.listener(|this, _, _, cx| {
                    let current = this.settings.clone(); let controller = this.fan.clone();
                    this.act(cx, "Downloading settings…", "Backup downloaded. Review the settings below and apply it explicitly.", async move {
                        let backup = actions::sync_download().await?;
                        let restored = current.restored(backup)?;
                        actions::save_preferences(&restored).await?;
                        // Download only stages preferences. Applying hardware changes requires Apply.
                        Ok((restored, controller))
                    }, |this, (restored, _)| { this.settings = restored; this.saved = this.settings.clone(); });
                }))).child(button("sync-logout", "Sign out", false, self.primary(), cx.listener(|this, _, _, cx| {
                    this.act(cx, "Signing out", "Signed out", actions::sync_logout(), |this, _| { this.sync_state = Some(Default::default()); });
                }))));
        let synced = panel()
            .w(px(390.))
            .max_w_full()
            .child(heading("Synced settings", 18.))
            .children(
                [
                    ("Fan mode", state.settings.fan_mode.clone()),
                    ("Theme", state.settings.theme.clone()),
                    (
                        "Auto start",
                        if state.settings.auto_start {
                            "Enabled".into()
                        } else {
                            "Disabled".into()
                        },
                    ),
                    (
                        "Minimize to tray",
                        if state.settings.minimize_to_tray {
                            "Enabled".into()
                        } else {
                            "Disabled".into()
                        },
                    ),
                ]
                .map(|(k, v)| {
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .py(px(5.))
                        .child(caption(k))
                        .child(label(v, 13., TEXT))
                }),
            );
        div()
            .flex()
            .gap(px(16.))
            .flex_wrap()
            .child(account)
            .child(synced)
            .into_any_element()
    }

    pub(super) fn about_view(&self, cx: &mut Cx<'_>) -> AnyElement {
        let modal_focus = cx.focus_handle();
        let card = div().flex().flex_col().gap(px(10.)).w(px(480.)).max_w_full()
            .shadow_lg().bg(rgb(HEADER)).rounded(px(12.)).border_1().border_color(rgb(BORDER)).overflow_hidden()
            .child(div().p(px(22.)).flex().flex_col().gap(px(10.)).child(div().flex().items_center().justify_between().child(icon("logo", ACCENT, 42.))
                .child(button("about-close", "Close", false, true, cx.listener(|this, _, _, cx| { this.about = false; cx.notify(); }))))
                .child(heading("ThinkUtils", 22.)).child(caption(format!("Version {}", env!("CARGO_PKG_VERSION"))))
                .child(caption("A native Linux utility for your ThinkPad: cooling, battery health, performance and system monitoring."))
                .child(key_value("Built with", "GPUI · Rust")).child(key_value("Licensed", "LGPL v3 / Commercial")))
            .child(div().p(px(22.)).border_t_1().border_color(rgb(BORDER)).flex().flex_col().gap(px(10.)).bg(rgb(PANEL)).child(div().flex().gap(px(8.)).child(button("about-github", "GitHub repository", false, true, |_, _, _| {
                desktop::open_external("https://github.com/vietanhdev/ThinkUtils");
            })).child(button("about-docs", "Documentation", false, true, |_, _, _| {
                desktop::open_external("https://thinkutils.nrl.ai/");
            }))).child(hint("Made for ThinkPad enthusiasts.")));
        div()
            .absolute()
            .inset_0()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(INK, 0.80))
            .occlude()
            .track_focus(&modal_focus)
            .key_context("about-modal")
            .child(card)
            .into_any_element()
    }

    pub(super) fn permission_view(&self, cx: &mut Cx<'_>) -> AnyElement {
        let modal_focus = cx.focus_handle();
        let card = div().flex().flex_col().w(px(510.)).max_h(px(454.)).rounded(px(12.)).border_1().border_color(rgb(BORDER))
            .bg(rgb(HEADER)).shadow_lg().overflow_hidden()
            .child(gpui::InteractiveElement::id(div(), "permission-body").flex_1().min_h(px(0.)).overflow_y_scroll().p(px(22.)).flex().flex_col().gap(px(10.))
                .child(heading("Permissions required", 21.)).child(caption("One-time setup"))
                .child(caption("ThinkUtils needs permission to access system files for controlling your laptop's hardware. This is a one-time setup that will allow the app to manage CPU, fan, and battery settings."))
                .children(["CPU frequency and governor control", "Fan speed control", "Battery charge thresholds", "Turbo boost settings"]
                    .map(|t| div().flex().items_center().gap(px(8.)).child(icon("security", OK, 16.)).child(caption(t))))
                .child(hint("You will normally be prompted for your password once. The installed fan helper is scoped to validated fan commands; existing packaged installs are left unchanged. Setup is optional and can be skipped.")))
            .child(div().flex().justify_end().gap(px(8.)).p(px(16.)).border_t_1().border_color(rgb(BORDER))
                .child(button("permission-skip", "Skip for now", false, self.primary(), cx.listener(|this, _, _, cx| { this.permission_prompt = false; cx.notify(); })))
                .child(button("permission-confirm", "Setup permissions", true, self.primary(), cx.listener(|this, _, _, cx| {
                    this.act(cx, "Waiting for authorization…", "Permissions configured. Restart ThinkUtils for all changes to take effect.", actions::run_permissions_setup(), |this, _| { this.permission_prompt = false; });
                }))));
        div()
            .absolute()
            .inset_0()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(INK, 0.80))
            .occlude()
            .track_focus(&modal_focus)
            .key_context("permission-modal")
            .child(card)
            .into_any_element()
    }
}

fn stat(
    title: &'static str,
    value: String,
    detail: &str,
    icon_name: &'static str,
    color: u32,
    width: gpui::Pixels,
) -> AnyElement {
    div()
        .w(width)
        .h(px(96.))
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(10.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .size(px(30.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(color, 0.13))
                .rounded(px(8.))
                .child(icon(icon_name, color, 18.)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(3.))
                .min_w(px(0.))
                .flex_1()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .min_w(px(0.))
                        .flex_1()
                        .child(label(title, 12., MUTED))
                        .child(short(&value, 12))
                        .text_size(px(21.))
                        .font(font(21., FontWeight::BOLD))
                        .whitespace_nowrap(),
                )
                .child(label(short(detail, 15), 12., MUTED)),
        )
        .into_any_element()
}

fn section_title(ic: &'static str, title: &'static str, subtitle: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(icon(ic, MUTED, 20.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(heading(title, 15.))
                .child(caption(short(subtitle, 46))),
        )
}

fn metric(key: &str, value: &str) -> AnyElement {
    div()
        .flex()
        .justify_between()
        .gap(px(12.))
        .child(label(short(key, 25), 13., MUTED))
        .child(label(
            short(value, 24),
            13.,
            if key == "Fan1" { TEXT } else { OK },
        ))
        .into_any_element()
}

fn manual_slider(this: &ThinkUtils, cx: &mut Cx<'_>) -> AnyElement {
    let level = this
        .home
        .sensors
        .fans
        .get("level")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(this.settings.fan_level)
        .min(7);
    let enabled = this.primary() && this.home.rights;
    div()
        .flex()
        .flex_col()
        .gap(px(9.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(caption("Manual fan level"))
                .child(label(format!("Level {level}"), 14., ACCENT)),
        )
        .child(div().flex().gap(px(5.)).children((0..=7).map(|n| {
            let selected = n == level;
            gpui::InteractiveElement::id(div(), format!("fan-level-{n}"))
                .role(Role::Button)
                .aria_label(format!("Fan level {n}"))
                .aria_selected(selected)
                .focusable()
                .tab_stop(true)
                .focus_visible(focus_ring)
                .flex_1()
                .h(px(34.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .bg(rgb(if selected { ACCENT_SOFT } else { RAISED }))
                .border_1()
                .border_color(rgb(if selected { ACCENT } else { BORDER }))
                .text_color(rgb(if selected { ACCENT } else { TEXT }))
                .when_compat(enabled, |e| e.cursor(CursorStyle::PointingHand))
                .when_compat(!enabled, |e| e.opacity(0.5))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !enabled {
                        return;
                    }
                    this.settings.fan_level = n;
                    this.save(cx);
                    if this.settings.fan_mode == fan_curve::FanMode::Manual {
                        this.change_fan(fan_curve::FanMode::Manual, cx);
                    }
                }))
                .child(n.to_string())
        })))
        .into_any_element()
}

fn curve_editor(this: &ThinkUtils, cx: &mut Cx<'_>) -> AnyElement {
    let points = this.settings.fan_curve_points.clone();
    let enabled = this.primary() && this.home.rights;
    let current = this.home.curve.temperature;
    let steps = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let temp_id = format!("curve-temp-{i}");
            let level_id = format!("curve-level-{i}");
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(hint(format!("Point {}", i + 1)))
                .child(step_text(
                    temp_id,
                    format!("{}°C", p.temp),
                    px(78.),
                    enabled,
                    cx.listener(move |this, add: &i32, _, cx| {
                        if let Some(v) = this.settings.fan_curve_points.get_mut(i) {
                            v.temp = (v.temp + add).clamp(fan_curve::MIN_TEMP, fan_curve::MAX_TEMP);
                            this.save(cx);
                            this.change_fan(fan_curve::FanMode::Curve, cx);
                        }
                    }),
                ))
                .child(step_text(
                    level_id,
                    format!("Level {}", p.level),
                    px(86.),
                    enabled,
                    cx.listener(move |this, add: &i32, _, cx| {
                        if let Some(v) = this.settings.fan_curve_points.get_mut(i) {
                            v.level = (v.level + add).clamp(0, 7);
                            this.save(cx);
                            this.change_fan(fan_curve::FanMode::Curve, cx);
                        }
                    }),
                ))
        })
        .collect::<Vec<_>>();
    let span = points.last().map_or(1, |p| {
        p.temp - points.first().map_or(p.temp - 1, |p| p.temp)
    }) as f64;
    let summary = format!(
        "{} points · {span:.0}° span · thermal curve{}",
        points.len(),
        current
            .map(|t| format!(" · current {t}°C"))
            .unwrap_or_default()
    );
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .child(label(summary, 12., INFO).font(mono(12.)))
        .child(div().flex().flex_col().gap(px(6.)).children(steps))
        .child(caption(
            "Increase or decrease each point. Curves pause themselves if a reading or write fails.",
        ))
        .child(hint(
            "Points are bounded from 30 to 95°C with levels 0 to 7. Keep temperatures increasing.",
        ))
        .into_any_element()
}

fn step_text(
    id: String,
    text: String,
    width: gpui::Pixels,
    enabled: bool,
    f: impl Fn(&i32, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let path = std::sync::Arc::new(f);
    let path_up = path.clone();
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .child(
            gpui::InteractiveElement::id(div(), format!("{id}-down"))
                .role(Role::Button)
                .aria_label("Decrease")
                .focusable()
                .tab_stop(true)
                .focus_visible(focus_ring)
                .size(px(30.))
                .rounded(px(4.))
                .bg(rgb(RAISED))
                .flex()
                .items_center()
                .justify_center()
                .when_compat(enabled, |d| {
                    d.cursor(CursorStyle::PointingHand)
                        .hover(|s| s.bg(rgb(HOVER)))
                })
                .on_click(move |_, w, cx| {
                    if enabled {
                        path(&-1, w, cx);
                    }
                })
                .child("−"),
        )
        .child(
            div()
                .w(width)
                .text_center()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(text),
        )
        .child(
            gpui::InteractiveElement::id(div(), format!("{id}-up"))
                .role(Role::Button)
                .aria_label("Increase")
                .focusable()
                .tab_stop(true)
                .focus_visible(focus_ring)
                .size(px(30.))
                .rounded(px(4.))
                .bg(rgb(RAISED))
                .flex()
                .items_center()
                .justify_center()
                .when_compat(enabled, |d| {
                    d.cursor(CursorStyle::PointingHand)
                        .hover(|s| s.bg(rgb(HOVER)))
                })
                .on_click(move |_, w, cx| {
                    if enabled {
                        path_up(&1, w, cx);
                    }
                })
                .child("+"),
        )
        .into_any_element()
}

fn threshold_stepper(
    id: &'static str,
    title: &'static str,
    value: u8,
    min: u8,
    max: u8,
    enabled: bool,
    cx: &mut Cx<'_>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .child(caption(title))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(button(
                    leak_id_from_owned(format!("{id}-down")),
                    "−",
                    false,
                    enabled && value > min,
                    {
                        cx.listener(move |this, _, _, cx| {
                            if id == "threshold-start" {
                                this.thresholds.start =
                                    this.thresholds.start.saturating_sub(5).max(min);
                            } else {
                                this.thresholds.stop =
                                    this.thresholds.stop.saturating_sub(5).max(min);
                            }
                            cx.notify();
                        })
                    },
                ))
                .child(label(format!("{value}%"), 21., ACCENT))
                .child(button(
                    leak_id_from_owned(format!("{id}-up")),
                    "+",
                    false,
                    enabled && value < max,
                    {
                        cx.listener(move |this, _, _, cx| {
                            if id == "threshold-start" {
                                this.thresholds.start = (this.thresholds.start + 5).min(max);
                            } else {
                                this.thresholds.stop = (this.thresholds.stop + 5).min(max);
                            }
                            cx.notify();
                        })
                    },
                )),
        )
        .into_any_element()
}

fn key_value(key: &'static str, value: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(caption(key))
        .child(label(value, 13., TEXT))
}

fn leak_id_from_owned(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

fn leak_id(value: &str) -> &'static str {
    // GPUI element IDs are view-local; a bounded caller-owned identity is needed
    // for dynamic lists. Hash collisions are resolved by GPUI's element tree.
    // An application-lifetime name lets process names with arbitrary content stay
    // out of identifiers entirely.
    Box::leak(format!("dynamic-{value}").into_boxed_str())
}

pub fn text_entry(
    id: &'static str,
    _placeholder: SharedString,
    text: &str,
    enabled: bool,
    cx: &mut Cx<'_>,
    _change: impl Fn(&String, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    // Use the field objects retained by the view for true inline editing. A
    // placeholder entry is only needed before the editor has been created.
    if let Some(input) = cx
        .try_global::<crate::ui::FieldStore>()
        .and_then(|s| s.editor(id))
    {
        return crate::input::display(&input, cx).into_any_element();
    }
    // A lightweight placeholder waits for focus. The first pointer gesture
    // creates a retained native editor and focuses it on the next frame.
    gpui::InteractiveElement::id(div(), format!("field-{id}"))
        .h(px(34.))
        .w_full()
        .flex_1()
        .min_w(px(0.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(rgb(INK))
        .border_1()
        .border_color(rgb(BORDER))
        .text_size(px(13.))
        .text_color(rgb(TEXT))
        .opacity(if enabled { 1. } else { 0.65 })
        .child(text.to_owned())
        .into_any_element()
}
