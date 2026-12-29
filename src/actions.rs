//! Asynchronous operations for the native view. Background jobs never block
//! painting or typing, and completion is applied only while the entity is live.
use thinkutils_lib::{
    battery, environment, fan_control, fan_curve, fan_curve::FanMode, mcp, monitor, performance,
    permissions, security, settings, sync, system_info, ApiResponse,
};

static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();

pub fn service() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("thinkutils-service")
            .enable_all()
            .build()
            .expect("service runtime")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewId {
    Home,
    Fan,
    Battery,
    Performance,
    Monitor,
    System,
    Security,
    Mcp,
    Sync,
}

impl ViewId {
    pub const ALL: [Self; 9] = [
        Self::Home,
        Self::Fan,
        Self::Battery,
        Self::Performance,
        Self::Monitor,
        Self::System,
        Self::Security,
        Self::Mcp,
        Self::Sync,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Fan => "Fan Control",
            Self::Battery => "Battery",
            Self::Performance => "Performance",
            Self::Monitor => "System Monitor",
            Self::System => "System Info",
            Self::Security => "Security",
            Self::Mcp => "AI Integration",
            Self::Sync => "Cloud Sync",
        }
    }
    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Home => "Quick settings and overview",
            Self::Fan => "Manage cooling and fan speeds",
            Self::Battery => "Monitor and optimize battery health",
            Self::Performance => "Optimize CPU and power settings",
            Self::Monitor => "Real-time resource monitoring",
            Self::System => "Your ThinkPad details",
            Self::Security => "Antivirus protection and security settings",
            Self::Mcp => "Connect AI assistants to your ThinkPad via MCP",
            Self::Sync => "Sync settings across devices",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Fan => "fan",
            Self::Battery => "battery",
            Self::Performance => "performance",
            Self::Monitor => "monitor",
            Self::System => "system",
            Self::Security => "security",
            Self::Mcp => "mcp",
            Self::Sync => "sync",
        }
    }
    pub fn needs_poll(self) -> bool {
        matches!(self, Self::Home | Self::Fan | Self::Monitor)
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Fan => "fan",
            Self::Battery => "battery",
            Self::Performance => "performance",
            Self::Monitor => "monitor",
            Self::System => "system",
            Self::Security => "security",
            Self::Mcp => "mcp",
            Self::Sync => "sync",
        }
    }
}

pub fn short<T>(result: Result<T, String>) -> Result<T, String> {
    result.map_err(|e| {
        eprintln!("[ThinkUtils] {e}");
        if e.chars().count() > 180 {
            "The operation failed. Check the application log for details.".into()
        } else {
            e
        }
    })
}

#[allow(dead_code)]
pub fn status<T>(result: ApiResponse<T>) -> Result<T, String> {
    short(result.into_result())
}

pub async fn save_preferences(settings: &settings::AppSettings) -> Result<(), String> {
    let s = settings.clone();
    short(
        tokio::task::spawn_blocking(move || s.save())
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string())),
    )
}

pub async fn apply_fan(
    controller: &fan_curve::FanController,
    mode: FanMode,
    level: u8,
    points: Vec<fan_curve::CurvePoint>,
) -> Result<String, String> {
    if mode == FanMode::Curve {
        controller.start_curve(points).await?;
        Ok("Thermal curve active. Manual overrides will pause it.".into())
    } else {
        let speed = match mode {
            FanMode::Auto => "auto",
            FanMode::Full => "full-speed",
            FanMode::Manual => level_string(level),
            FanMode::Curve => unreachable!(),
        };
        let text = controller.set_speed(speed.into(), true).await?;
        Ok(format!(
            "{} · {text}",
            if mode == FanMode::Auto {
                "Automatic cooling"
            } else {
                "Fan level set"
            }
        ))
    }
}

fn level_string(level: u8) -> &'static str {
    ["0", "1", "2", "3", "4", "5", "6", "7"][usize::from(level.min(7))]
}

#[allow(dead_code)]
pub async fn set_fan(
    controller: &fan_curve::FanController,
    speed: String,
    interactive: bool,
) -> Result<String, String> {
    controller.set_speed(speed, interactive).await
}

pub async fn load_home(fan: &fan_curve::FanController) -> HomeInfo {
    let (monitor, cpu, memory, sensors, battery, thresholds, governor, profile, turbo, rights, cap) = tokio::join!(
        load_monitor(),
        tokio::task::spawn_blocking(|| performance::get_cpu_info().into_result()),
        load_machine(),
        load_sensors(),
        load_battery(),
        load_thresholds(),
        load_governor(),
        load_profile(),
        load_turbo(),
        load_fan_rights(),
        tokio::task::spawn_blocking(|| fan_control::get_fan_capability().into_result()),
    );
    let cap = short(cap.map_err(|e| e.to_string()).and_then(|r| r));
    let errors = [
        rights.as_ref().err().cloned(),
        cap.as_ref().err().cloned(),
        cpu.as_ref().err().map(|e| e.to_string()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let cap = cap.ok();
    let cap_message_id = cap.as_ref().map(|c| c.message.clone());
    let rights = rights.unwrap_or(false);
    HomeInfo {
        cpu: cpu
            .ok()
            .and_then(Result::ok)
            .unwrap_or_else(|| performance::CpuInfo {
                governor: String::new(),
                min_freq: 0,
                max_freq: 0,
                current_freq: 0,
                available_governors: vec![],
            }),
        memory,
        sensors: sensors.unwrap_or(fan_control::SensorData {
            temps: Default::default(),
            fans: Default::default(),
        }),
        battery: battery.ok().and_then(|v| v.into_iter().next()),
        thresholds: thresholds.unwrap_or(battery::BatteryThresholds {
            start: 30,
            stop: 80,
        }),
        governor: governor.governor,
        profile: profile.current,
        turbo,
        rights,
        readiness: cap
            .as_ref()
            .map(|r| FanReadiness::from(r.readiness.clone()))
            .unwrap_or(FanReadiness::NoThinkpadFan),
        cap_message: cap_message_id.unwrap_or_default(),
        curve: fan.subscribe().borrow().clone(),
        monitor: monitor.ok(),
        error: errors.into_iter().next(),
    }
}

async fn load_machine() -> monitor::MemoryStats {
    short(monitor::get_system_monitor().await.into_result())
        .map(|data| data.memory)
        .unwrap_or(monitor::MemoryStats {
            total: 0,
            used: 0,
            available: 0,
            usage_percent: 0.,
            swap_total: 0,
            swap_used: 0,
        })
}

#[allow(dead_code)]
pub async fn load_settings() -> Result<settings::AppSettings, String> {
    short(
        tokio::task::spawn_blocking(settings::AppSettings::load)
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string()),
    )
}

pub async fn load_governor() -> thinkutils_lib::performance::CpuInfo {
    tokio::task::spawn_blocking(|| {
        performance::get_cpu_info()
            .into_result()
            .unwrap_or_else(|_| thinkutils_lib::performance::CpuInfo {
                governor: "Unavailable".into(),
                min_freq: 0,
                max_freq: 0,
                current_freq: 0,
                available_governors: Vec::new(),
            })
    })
    .await
    .ok()
    .unwrap_or_else(|| {
        performance::get_cpu_info()
            .into_result()
            .unwrap_or_else(|_| thinkutils_lib::performance::CpuInfo {
                governor: "Unavailable".into(),
                min_freq: 0,
                max_freq: 0,
                current_freq: 0,
                available_governors: Vec::new(),
            })
    })
}

pub async fn load_profile() -> thinkutils_lib::performance::PowerProfile {
    tokio::task::spawn_blocking(|| performance::get_power_profile().into_result())
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| {
            performance::get_power_profile().into_result().unwrap_or(
                thinkutils_lib::performance::PowerProfile {
                    current: "Unavailable".into(),
                    available: ["power-saver", "balanced", "performance"]
                        .map(String::from)
                        .to_vec(),
                },
            )
        })
}

pub async fn load_turbo() -> Option<bool> {
    tokio::task::spawn_blocking(|| performance::get_turbo_boost_status().into_result().ok())
        .await
        .ok()
        .flatten()
}

pub async fn load_sensors() -> Result<thinkutils_lib::fan_control::SensorData, String> {
    short(
        tokio::task::spawn_blocking(fan_control::get_sensor_data)
            .await
            .map_err(|e| e.to_string())?
            .into_result(),
    )
}

pub async fn load_fan_rights() -> Result<bool, String> {
    short(
        tokio::task::spawn_blocking(|| fan_control::check_permissions().into_result())
            .await
            .map_err(|e| e.to_string())?,
    )
}

pub async fn load_battery() -> Result<Vec<thinkutils_lib::battery::BatteryInfo>, String> {
    short(
        tokio::task::spawn_blocking(|| battery::get_battery_info().into_result())
            .await
            .map_err(|e| e.to_string())?,
    )
}

pub async fn load_power() -> Result<f32, String> {
    short(battery::get_power_consumption().into_result())
}

pub async fn load_thresholds() -> Result<thinkutils_lib::battery::BatteryThresholds, String> {
    short(
        tokio::task::spawn_blocking(|| battery::get_battery_thresholds().into_result())
            .await
            .map_err(|e| e.to_string())?,
    )
}

pub async fn apply_threshold(start: u8, stop: u8) -> Result<String, String> {
    if start >= stop || stop > 100 {
        return Err("Set the start below the stop, with both between 0 and 100%.".into());
    }
    short(
        battery::set_battery_thresholds(start, stop)
            .await
            .into_result(),
    )
}

pub async fn apply_governor(governor: String) -> Result<String, String> {
    eprintln!("[ThinkUtils] applying governor {governor}");
    short(performance::set_cpu_governor(governor).await.into_result())
}
pub async fn apply_profile(profile: String) -> Result<String, String> {
    short(performance::set_power_profile(profile).await.into_result())
}
pub async fn apply_turbo(enabled: bool) -> Result<String, String> {
    short(performance::set_turbo_boost(enabled).await.into_result())
}

pub async fn run_permissions_setup() -> Result<String, String> {
    short(permissions::setup_permissions().await.into_result())
}

pub async fn load_monitor() -> Result<monitor::SystemMonitor, String> {
    short(monitor::get_system_monitor().await.into_result())
}
pub async fn load_system() -> Result<system_info::SystemInfo, String> {
    short(
        tokio::task::spawn_blocking(|| system_info::get_system_info().into_result())
            .await
            .map_err(|e| e.to_string())?,
    )
}
pub async fn load_report() -> Result<environment::SystemReport, String> {
    short(
        tokio::task::spawn_blocking(|| environment::get_system_report().into_result())
            .await
            .map_err(|e| e.to_string())?,
    )
}
pub async fn load_security() -> Result<security::SecurityStatus, String> {
    short(security::get_security_status().await.into_result())
}
pub async fn install_security() -> Result<security::InstallResponse, String> {
    short(Ok(security::install_clamav().await))
}
pub async fn update_security() -> Result<String, String> {
    short(security::update_virus_definitions().await.into_result())
}
pub async fn quick_scan() -> Result<security::ScanResult, String> {
    short(security::quick_scan().await.into_result())
}
pub async fn scan_path(path: String) -> Result<security::ScanResult, String> {
    short(security::scan_path(path).await.into_result())
}

pub async fn load_mcp(state: &mcp::McpState) -> mcp::McpStatus {
    mcp::get_mcp_status(state).await
}
pub async fn start_mcp(state: &mcp::McpState, host: String, port: u16) -> Result<String, String> {
    short(
        mcp::start_mcp_server(state, host, port)
            .await
            .and_then(ApiResponse::into_result),
    )
}
pub async fn stop_mcp(state: &mcp::McpState) -> Result<String, String> {
    short(
        mcp::stop_mcp_server(state)
            .await
            .and_then(ApiResponse::into_result),
    )
}

pub async fn sync_status() -> Result<sync::SyncState, String> {
    short(sync::google_auth_status().await.into_result())
}
pub async fn sync_login() -> Result<sync::AuthInitResponse, String> {
    short(sync::google_auth_init().await.into_result())
}
pub async fn sync_upload(settings: sync::UserSettings) -> Result<String, String> {
    short(sync::sync_to_cloud(settings).await.into_result())
}
pub async fn sync_download() -> Result<sync::UserSettings, String> {
    short(sync::sync_from_cloud().await.into_result())
}
pub async fn sync_logout() -> Result<String, String> {
    short(sync::google_logout().await.into_result())
}

#[derive(Clone)]
pub struct HomeInfo {
    pub cpu: performance::CpuInfo,
    pub memory: thinkutils_lib::monitor::MemoryStats,
    pub sensors: fan_control::SensorData,
    pub battery: Option<battery::BatteryInfo>,
    pub thresholds: battery::BatteryThresholds,
    #[allow(dead_code)]
    pub governor: String,
    pub profile: String,
    pub turbo: Option<bool>,
    pub rights: bool,
    pub readiness: FanReadiness,
    pub cap_message: String,
    pub curve: fan_curve::CurveStatus,
    pub monitor: Option<monitor::SystemMonitor>,
    pub error: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum FanReadiness {
    NoThinkpadFan,
    Ready,
    NeedsModuleParam,
}

impl From<thinkutils_lib::fan_control::FanReadiness> for FanReadiness {
    fn from(value: thinkutils_lib::fan_control::FanReadiness) -> Self {
        use thinkutils_lib::fan_control::FanReadiness as Readiness;
        match value {
            Readiness::Ready => Self::Ready,
            Readiness::NeedsModuleParam => Self::NeedsModuleParam,
            Readiness::NoThinkpadFan => Self::NoThinkpadFan,
        }
    }
}

impl Default for HomeInfo {
    fn default() -> Self {
        Self {
            cpu: performance::CpuInfo {
                governor: String::new(),
                min_freq: 0,
                max_freq: 0,
                current_freq: 0,
                available_governors: vec![],
            },
            memory: monitor::MemoryStats {
                total: 0,
                used: 0,
                available: 0,
                usage_percent: 0.,
                swap_total: 0,
                swap_used: 0,
            },
            sensors: fan_control::SensorData {
                temps: Default::default(),
                fans: Default::default(),
            },
            battery: None,
            thresholds: battery::BatteryThresholds {
                start: 30,
                stop: 80,
            },
            governor: String::new(),
            profile: String::new(),
            turbo: None,
            rights: false,
            readiness: FanReadiness::NoThinkpadFan,
            cap_message: String::new(),
            curve: fan_curve::CurveStatus::default(),
            monitor: None,
            error: None,
        }
    }
}
