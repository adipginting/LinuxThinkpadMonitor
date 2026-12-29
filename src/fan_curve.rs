use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{watch, Mutex};
use tokio::time::sleep;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FanMode {
    Auto,
    Manual,
    #[serde(alias = "full-speed", alias = "disengaged")]
    Full,
    Curve,
}

impl FanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Full => "full",
            Self::Curve => "curve",
        }
    }

    pub fn from_level(level: &str) -> Option<(Self, Option<u8>)> {
        match level {
            "auto" => Some((Self::Auto, None)),
            "full-speed" | "disengaged" => Some((Self::Full, None)),
            s => s
                .parse()
                .ok()
                .filter(|v| *v <= 7)
                .map(|v| (Self::Manual, Some(v))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub temp: i32,
    pub level: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanCurveConfig {
    pub enabled: bool,
    pub points: Vec<CurvePoint>,
}

impl Default for FanCurveConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            points: vec![
                CurvePoint { temp: 40, level: 0 },
                CurvePoint { temp: 50, level: 1 },
                CurvePoint { temp: 60, level: 3 },
                CurvePoint { temp: 70, level: 5 },
                CurvePoint { temp: 80, level: 7 },
            ],
        }
    }
}

pub const MIN_TEMP: i32 = 30;
pub const MAX_TEMP: i32 = 95;

pub fn validate_points(points: &[CurvePoint]) -> Result<(), String> {
    if points.len() < 2
        || points
            .iter()
            .any(|p| !(MIN_TEMP..=MAX_TEMP).contains(&p.temp) || !(0..=7).contains(&p.level))
        || points.windows(2).any(|p| p[0].temp >= p[1].temp)
    {
        return Err("Use increasing temperatures from 30 to 95°C and levels from 0 to 7.".into());
    }
    Ok(())
}

/// Calculate fan level based on temperature and curve points
fn calculate_fan_level(temp: i32, points: &[CurvePoint]) -> i32 {
    if points.is_empty() {
        return 0;
    }

    // The controller validates point order before activating a curve.
    let sorted_points = points;

    // If temp is below first point, use first level
    if temp <= sorted_points[0].temp {
        return sorted_points[0].level;
    }

    // If temp is above last point, use last level
    if temp >= sorted_points[sorted_points.len() - 1].temp {
        return sorted_points[sorted_points.len() - 1].level;
    }

    // Find the two points to interpolate between
    for i in 0..sorted_points.len() - 1 {
        if temp >= sorted_points[i].temp && temp <= sorted_points[i + 1].temp {
            // Linear interpolation
            let t = (temp - sorted_points[i].temp) as f64
                / (sorted_points[i + 1].temp - sorted_points[i].temp) as f64;
            let level = sorted_points[i].level as f64
                + t * (sorted_points[i + 1].level - sorted_points[i].level) as f64;
            return level.round() as i32;
        }
    }

    sorted_points[sorted_points.len() - 1].level
}

/// Get CPU temperature from sensors
pub fn get_cpu_temperature() -> Result<i32, String> {
    use std::fs;
    use std::path::Path;

    // Try to read from common thermal zones
    let thermal_zones = [
        "/sys/class/thermal/thermal_zone0/temp",
        "/sys/class/thermal/thermal_zone1/temp",
        "/sys/class/thermal/thermal_zone2/temp",
    ];

    for zone in &thermal_zones {
        if Path::new(zone).exists() {
            if let Ok(content) = fs::read_to_string(zone) {
                if let Ok(temp_millidegrees) = content.trim().parse::<i32>() {
                    let temp = temp_millidegrees / 1000;
                    // Sanity check: temperature should be between 0 and 120°C
                    if temp > 0 && temp < 120 {
                        return Ok(temp);
                    }
                }
            }
        }
    }

    // Try hwmon sensors
    let hwmon_path = "/sys/class/hwmon";
    if let Ok(entries) = fs::read_dir(hwmon_path) {
        for entry in entries.flatten() {
            let path = entry.path();

            // Look for CPU or package temperature
            for i in 1..10 {
                let temp_label_path = path.join(format!("temp{}_label", i));
                let temp_input_path = path.join(format!("temp{}_input", i));

                if temp_label_path.exists() && temp_input_path.exists() {
                    if let Ok(label) = fs::read_to_string(&temp_label_path) {
                        let label_lower = label.to_lowercase();
                        if label_lower.contains("cpu")
                            || label_lower.contains("package")
                            || label_lower.contains("core")
                        {
                            if let Ok(content) = fs::read_to_string(&temp_input_path) {
                                if let Ok(temp_millidegrees) = content.trim().parse::<i32>() {
                                    let temp = temp_millidegrees / 1000;
                                    if temp > 0 && temp < 120 {
                                        return Ok(temp);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Err("Could not read CPU temperature".to_string())
}

/// How long the firmware watchdog waits before forcing the fan back to auto.
///
/// Shared with the helper script's whitelist, which only accepts this exact
/// value. thinkpad_acpi's watchdog is one-shot and only rearms when it receives
/// a fan command, so it is re-armed on a timer — see [`watchdog_due`] for why
/// re-arming on level change alone was not enough.
use crate::fan_control::FAN_WATCHDOG_SECS;

/// Arm the firmware watchdog so the fan reverts to auto if this process dies.
///
/// Best-effort: an install whose helper predates watchdog support will reject
/// the command, and a failure here must not stop the curve from running.
async fn arm_fan_watchdog() -> Result<(), String> {
    write_fan_command(&format!("watchdog {}", FAN_WATCHDOG_SECS)).await
}

/// Whether the firmware watchdog is due to be re-armed.
///
/// The watchdog is one-shot: it counts down from the last fan command and hands
/// the fan back to the firmware when it reaches zero. Re-arming only on level
/// change looks right, but a curve sitting at a steady temperature issues no fan
/// commands at all — so the fan silently reverted to automatic control roughly
/// [`FAN_WATCHDOG_SECS`] after the temperature settled, which is the *common*
/// case rather than an edge case. `last_level` still matched the target, so
/// nothing rewrote it and the UI went on reporting the curve as active.
///
/// Re-armed at half the interval so one slow or skipped tick cannot expire it.
fn watchdog_due(since_last_arm: Duration) -> bool {
    since_last_arm >= Duration::from_secs((FAN_WATCHDOG_SECS / 2) as u64)
}

/// Set fan speed with pkexec fallback using the dedicated helper script.
/// Only attempts pkexec if the helper and polkit rule are both installed
/// (guaranteeing passwordless operation for the background task).
async fn set_fan_speed_internal(level: i32) -> Result<(), String> {
    let command = if (0..=7).contains(&level) {
        format!("level {}", level)
    } else {
        return Err("Invalid fan level".to_string());
    };

    write_fan_command(&command).await
}

/// Write a single command to /proc/acpi/ibm/fan, elevating via the helper when
/// a direct write is not permitted.
async fn write_fan_command(command: &str) -> Result<(), String> {
    use std::fs;
    use std::io::Write;

    if crate::hardware_root::is_simulated() {
        return Err("Hardware profiles are read-only.".into());
    }
    let fan_level_path = "/proc/acpi/ibm/fan";

    // Try direct write first
    if let Ok(mut file) = fs::OpenOptions::new().write(true).open(fan_level_path) {
        if file.write_all(command.as_bytes()).is_ok() {
            return Ok(());
        }
    }

    // Use dedicated helper if installed (polkit rule grants passwordless access).
    // We only check the helper because /etc/polkit-1/rules.d/ is root-only.
    let Some(helper) = crate::fan_control::helper_path() else {
        return Err("No write permission. Grant permissions to enable fan curve mode.".to_string());
    };

    let output = tokio::process::Command::new("pkexec")
        .arg(helper)
        .arg(command)
        .output()
        .await
        .map_err(|e| format!("Failed to execute helper: {}", e))?;

    if output.status.success() {
        Ok(())
    } else {
        Err("Failed to set fan speed via helper".to_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CurveStatus {
    pub active: bool,
    pub temperature: Option<i32>,
    pub applied: Option<i32>,
    pub error: Option<String>,
}

#[derive(Debug, Default)]
struct Control {
    points: Option<Vec<CurvePoint>>,
    last_level: Option<i32>,
    last_armed: Option<Instant>,
    owns_fan: bool,
    stopping: bool,
}

/// One writer for the UI, MCP, the two-second loop and shutdown. In particular,
/// leaving a curve for a manual speed must not let a late tick overwrite it.
#[derive(Debug, Clone)]
pub struct FanController {
    state: Arc<Mutex<Control>>,
    updates: watch::Sender<CurveStatus>,
}

impl Default for FanController {
    fn default() -> Self {
        Self {
            state: Arc::default(),
            updates: watch::channel(CurveStatus::default()).0,
        }
    }
}

impl FanController {
    pub fn subscribe(&self) -> watch::Receiver<CurveStatus> {
        self.updates.subscribe()
    }

    pub async fn set_speed(&self, speed: String, interactive: bool) -> Result<String, String> {
        let mut state = self.state.lock().await;
        if state.stopping {
            return Err("Fan controller is shutting down.".into());
        }
        if !interactive && crate::fan_control::check_permissions().data != Some(true) {
            return Err("Grant permissions in ThinkUtils first.".into());
        }
        let result = crate::fan_control::set_fan_speed(speed.clone())
            .await
            .into_result()?;
        *state = Control {
            owns_fan: speed != "auto",
            ..Control::default()
        };
        self.updates.send_replace(CurveStatus::default());
        if state.owns_fan {
            let _ = state.arm().await;
        }
        Ok(result)
    }

    pub async fn start_curve(&self, points: Vec<CurvePoint>) -> Result<(), String> {
        validate_points(&points)?;
        let mut state = self.state.lock().await;
        if state.stopping {
            return Err("Fan controller is shutting down.".into());
        }
        let temp = get_cpu_temperature()?;
        let level = calculate_fan_level(temp, &points);
        // Do not persist a mode switch or report success until the first write.
        set_fan_speed_internal(level).await?;
        state.points = Some(points);
        state.owns_fan = true;
        state.last_level = Some(level);
        if let Err(error) = state.arm().await {
            let restore = state.restore().await;
            return Err(match restore {
                Ok(()) => format!("{error} Restored automatic fan control."),
                Err(e) => format!("{error} Could not restore automatic control: {e}"),
            });
        }
        self.updates.send_replace(CurveStatus {
            active: true,
            temperature: Some(temp),
            applied: Some(level),
            error: None,
        });
        Ok(())
    }

    pub async fn run(&self) {
        loop {
            sleep(Duration::from_secs(2)).await;
            let mut state = self.state.lock().await;
            if state.stopping {
                return;
            }
            if state.points.is_some() {
                if crate::hardware_root::is_simulated() {
                    state.restore().await.ok();
                    state.last_level = None;
                    self.updates.send_replace(CurveStatus {
                        active: false,
                        error: Some(
                            "Thermal control is disabled in read-only hardware profile mode."
                                .into(),
                        ),
                        ..Default::default()
                    });
                    state.points = None;
                    continue;
                }
                let status = state.tick().await;
                self.updates.send_replace(status);
            } else if state.owns_fan && state.watchdog_due() {
                if let Err(error) = state.arm().await {
                    let status = CurveStatus {
                        active: true,
                        temperature: None,
                        applied: state.last_level,
                        error: Some(format!("Watchdog re-arm failed: {error}")),
                    };
                    let _ = state.restore().await;
                    self.updates.send_replace(status);
                }
            }
        }
    }

    pub fn shutdown_blocking(&self) -> Result<(), String> {
        if crate::hardware_root::is_simulated() {
            return Ok(());
        }
        let controller = self.clone();
        crate::service().block_on(controller.shutdown())
    }

    pub async fn shutdown(&self) -> Result<(), String> {
        // The GPUI quit observer is bounded by 200ms. A helper restore may
        // still exceed that, so publish `stopping` first and keep a blocking
        // restore for callers that can wait for real hardware completion.
        let mut state = tokio::time::timeout(Duration::from_millis(50), self.state.lock()).await;
        let state = match state.as_mut() {
            Ok(state) => state,
            Err(_) => return Err("Fan shutdown timed out; firmware watchdog remains armed.".into()),
        };
        state.stopping = true;
        tokio::time::timeout(Duration::from_millis(120), state.restore())
            .await
            .map_err(|_| "Fan restore timed out; firmware watchdog remains armed.".to_string())?
    }
}

impl Control {
    fn watchdog_due(&self) -> bool {
        self.last_armed.is_none_or(|t| watchdog_due(t.elapsed()))
    }

    async fn arm(&mut self) -> Result<(), String> {
        arm_fan_watchdog().await?;
        self.last_armed = Some(Instant::now());
        Ok(())
    }

    async fn restore(&mut self) -> Result<(), String> {
        if self.owns_fan {
            write_fan_command("level auto").await?;
            self.owns_fan = false;
        }
        self.last_level = None;
        self.last_armed = None;
        Ok(())
    }

    async fn tick(&mut self) -> CurveStatus {
        let mut status = CurveStatus {
            active: true,
            ..Default::default()
        };
        let result = match get_cpu_temperature() {
            Ok(temp) => {
                status.temperature = Some(temp);
                let target = calculate_fan_level(temp, self.points.as_deref().unwrap());
                if self.last_level == Some(target) {
                    if self.watchdog_due() {
                        return match self.arm().await {
                            Ok(()) => CurveStatus {
                                applied: self.last_level,
                                ..status
                            },
                            Err(error) => {
                                let status = CurveStatus {
                                    active: true,
                                    temperature: status.temperature,
                                    applied: self.last_level,
                                    error: Some(error),
                                };
                                let _ = self.restore().await;
                                status
                            }
                        };
                    }
                    Ok(())
                } else {
                    let level_changed = Some(target) != self.last_level;
                    let result = match set_fan_speed_internal(target).await {
                        Ok(()) => {
                            self.owns_fan = true;
                            self.last_level = Some(target);
                            if level_changed || self.watchdog_due() {
                                self.arm().await
                            } else {
                                Ok(())
                            }
                        }
                        Err(error) => Err(error),
                    };
                    result
                }
            }
            Err(e) => Err(e),
        };
        if let Err(error) = result {
            // A stale low speed can be dangerous. Give control back to firmware
            // when readings or writes fail, and retry on the next tick.
            self.last_level = None;
            status.error = Some(match self.restore().await {
                Ok(()) => format!("{error} Curve paused."),
                Err(e) => format!("{error} Could not restore automatic control: {e}"),
            });
        }
        status.applied = self.last_level;
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The regression this exists for: the curve re-armed the watchdog only when
    /// the level changed, so a machine sitting at a steady temperature issued no
    /// fan commands and the firmware took the fan back after FAN_WATCHDOG_SECS.
    ///
    /// The loop ticks every 2s, so this asserts the re-arm lands with room to
    /// spare rather than on the exact boundary.
    #[test]
    fn watchdog_is_rearmed_well_before_the_firmware_gives_up() {
        let expiry = Duration::from_secs(FAN_WATCHDOG_SECS as u64);

        assert!(
            !watchdog_due(Duration::from_secs(0)),
            "no re-arm needed immediately after arming"
        );

        let due_at = (1..=FAN_WATCHDOG_SECS as u64)
            .map(Duration::from_secs)
            .find(|d| watchdog_due(*d))
            .expect("must become due before the firmware watchdog expires");

        assert!(
            due_at < expiry,
            "re-arm becomes due at {:?} but the firmware gives up at {:?}",
            due_at,
            expiry
        );

        // At least one full 2s tick has to fit between "due" and "expired",
        // otherwise a single slow iteration loses the fan.
        assert!(
            expiry - due_at >= Duration::from_secs(2),
            "only {:?} of slack between due ({:?}) and expiry ({:?}) - one \
             delayed tick would let the watchdog fire",
            expiry - due_at,
            due_at,
            expiry
        );
    }

    /// A level held across many ticks is the case that used to silently stop
    /// steering the fan, so walk the actual loop cadence rather than a single
    /// duration.
    #[test]
    fn holding_one_level_still_keeps_the_watchdog_alive() {
        const TICK: u64 = 2;
        let mut since_arm = Duration::from_secs(0);
        let mut rearms = 0;

        // Five minutes at a dead-steady temperature: no level change, ever.
        for _ in 0..(300 / TICK) {
            since_arm += Duration::from_secs(TICK);
            if watchdog_due(since_arm) {
                rearms += 1;
                since_arm = Duration::from_secs(0);
            }
            assert!(
                since_arm < Duration::from_secs(FAN_WATCHDOG_SECS as u64),
                "watchdog went {:?} without a re-arm - the fan would have \
                 reverted to firmware control",
                since_arm
            );
        }

        assert!(
            rearms >= 9,
            "expected roughly one re-arm per {}s over 5 minutes, got {}",
            FAN_WATCHDOG_SECS / 2,
            rearms
        );
    }

    #[test]
    fn test_calculate_fan_level() {
        let points = vec![
            CurvePoint { temp: 40, level: 0 },
            CurvePoint { temp: 50, level: 1 },
            CurvePoint { temp: 60, level: 3 },
            CurvePoint { temp: 70, level: 5 },
            CurvePoint { temp: 80, level: 7 },
        ];

        // Below first point
        assert_eq!(calculate_fan_level(35, &points), 0);

        // At points
        assert_eq!(calculate_fan_level(40, &points), 0);
        assert_eq!(calculate_fan_level(50, &points), 1);
        assert_eq!(calculate_fan_level(60, &points), 3);

        // Between points (interpolation)
        assert_eq!(calculate_fan_level(45, &points), 1); // Rounded from 0.5
        assert_eq!(calculate_fan_level(55, &points), 2); // Rounded from 2.0

        // Above last point
        assert_eq!(calculate_fan_level(85, &points), 7);
    }
}
