//! Keep the existing Linux data directory and both historical JSON keys.
//! The UI edits one typed copy; saves replace the entire file atomically.

use crate::fan_curve::{validate_points, CurvePoint, FanCurveConfig, FanMode};
use crate::sync::UserSettings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "com.vietanhnv.thinkutils";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(skip_serializing)]
    pub fan_curve_enabled: Option<bool>,
    pub fan_mode: FanMode,
    pub fan_level: u8,
    pub fan_curve_points: Vec<CurvePoint>,
    pub battery_start_threshold: u8,
    pub battery_stop_threshold: u8,
    pub cpu_governor: String,
    pub turbo_boost_enabled: bool,
    pub power_profile: String,
    pub auto_start: bool,
    pub minimize_to_tray: bool,
    pub theme: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            fan_curve_enabled: None,
            fan_mode: FanMode::Auto,
            fan_level: 0,
            fan_curve_points: FanCurveConfig::default().points,
            battery_start_threshold: 40,
            battery_stop_threshold: 80,
            cpu_governor: "powersave".into(),
            turbo_boost_enabled: true,
            power_profile: "balanced".into(),
            auto_start: false,
            minimize_to_tray: true,
            theme: "system".into(),
        }
    }
}

fn path() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .map(|p| p.join(APP_ID).join("settings.json"))
        .ok_or_else(|| io::Error::other("No local data directory"))
}

fn read_store(path: &Path) -> io::Result<Map<String, Value>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e),
    }
}

impl AppSettings {
    pub fn load() -> io::Result<Self> {
        Self::load_from(&path()?)
    }

    fn load_from(path: &Path) -> io::Result<Self> {
        let mut store = read_store(path)?;
        let app = store.remove("app_settings");
        let mut settings: Self = app
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        let mut enabled = settings.fan_curve_enabled;
        if let Some(value) = store.remove("fan_curve") {
            let curve: FanCurveConfig = serde_json::from_value(value)?;
            // The editor saved its actual points separately from the default
            // points in app_settings. Prefer the editor's values on upgrade.
            settings.fan_curve_points = curve.points;
            enabled.get_or_insert(curve.enabled);
        }
        match enabled {
            Some(true) => settings.fan_mode = FanMode::Curve,
            Some(false) if settings.fan_mode == FanMode::Curve => settings.fan_mode = FanMode::Auto,
            _ => {}
        }
        settings.validate().map_err(io::Error::other)?;
        Ok(settings)
    }

    fn validate(&self) -> Result<(), String> {
        if self.fan_level > 7 {
            return Err("Fan level must be between 0 and 7.".into());
        }
        if self.battery_start_threshold >= self.battery_stop_threshold
            || self.battery_stop_threshold > 100
        {
            return Err("The start threshold must be below the stop threshold (0–100%).".into());
        }
        validate_points(&self.fan_curve_points)
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&path()?)
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        self.validate().map_err(io::Error::other)?;
        let mut store = read_store(path)?;
        let enabled = self.fan_mode == FanMode::Curve;
        let mut app = serde_json::to_value(self)?;
        app["fan_curve_enabled"] = json!(enabled);
        store.insert("app_settings".into(), app);
        store.insert(
            "fan_curve".into(),
            json!({"enabled": enabled, "points": self.fan_curve_points}),
        );
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("Missing settings directory"))?;
        fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut temp, &store)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    }

    pub fn backup(&self) -> UserSettings {
        UserSettings {
            fan_mode: self.fan_mode.as_str().into(),
            fan_level: self.fan_level,
            fan_curve: Some(self.fan_curve_points.clone()),
            battery_start_threshold: Some(self.battery_start_threshold),
            battery_stop_threshold: Some(self.battery_stop_threshold),
            auto_start: self.auto_start,
            minimize_to_tray: self.minimize_to_tray,
            theme: self.theme.clone(),
        }
    }

    /// Validate a downloaded backup before it can affect the running controller.
    pub fn restored(&self, backup: UserSettings) -> Result<Self, String> {
        let restored = Self {
            fan_mode: serde_json::from_value(Value::String(backup.fan_mode))
                .map_err(|_| "Unrecognized fan mode in backup")?,
            fan_level: backup.fan_level,
            fan_curve_points: backup
                .fan_curve
                .unwrap_or_else(|| self.fan_curve_points.clone()),
            battery_start_threshold: backup
                .battery_start_threshold
                .unwrap_or(self.battery_start_threshold),
            battery_stop_threshold: backup
                .battery_stop_threshold
                .unwrap_or(self.battery_stop_threshold),
            auto_start: backup.auto_start,
            minimize_to_tray: backup.minimize_to_tray,
            theme: backup.theme,
            ..self.clone()
        };
        restored.validate()?;
        Ok(restored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_old_store_and_round_trips_the_edited_curve() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r#"{
            "app_settings":{"fan_mode":"curve","fan_level":4,"fan_curve_enabled":true},
            "fan_curve":{"enabled":true,"points":[{"temp":40,"level":2},{"temp":90,"level":7}]},
            "other":42
        }"#,
        )
        .unwrap();
        let mut s = AppSettings::load_from(&path).unwrap();
        assert_eq!(s.fan_mode, FanMode::Curve);
        assert_eq!(s.fan_curve_points[0].level, 2);
        s.fan_mode = FanMode::Manual;
        s.save_to(&path).unwrap();
        let disk = read_store(&path).unwrap();
        assert_eq!(disk["other"], 42);
        assert_eq!(disk["fan_curve"]["enabled"], false);
        assert_eq!(disk["app_settings"]["fan_curve_enabled"], false);
        let reloaded = AppSettings::load_from(&path).unwrap();
        assert_eq!(reloaded.fan_level, 4);
        assert_eq!(reloaded.fan_mode, FanMode::Manual);
        assert_eq!(reloaded.fan_curve_points, s.fan_curve_points);
    }

    #[test]
    fn missing_file_is_normal_but_corrupt_data_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = AppSettings::load_from(&path).unwrap();
        assert_eq!(settings.fan_mode, FanMode::Auto);
        fs::write(&path, "{broken").unwrap();
        assert!(AppSettings::load_from(&path).is_err());
        assert!(settings.save_to(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{broken");
    }

    #[test]
    fn old_backups_preserve_the_local_curve_and_reject_bad_values() {
        let mut settings = AppSettings::default();
        settings.fan_curve_points[0].level = 1;
        let old = UserSettings::default();
        assert_eq!(
            settings.restored(old).unwrap().fan_curve_points,
            settings.fan_curve_points
        );
        let mut backup = settings.backup();
        backup.fan_level = 12;
        assert!(settings.restored(backup).is_err());
    }
}
