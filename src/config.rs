use std::fs;
use std::path::PathBuf;

use chrono::{Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

use crate::astro::time::format_tz_abbrev;
use crate::astro::HorizonProfile;
use crate::catalog::LookupSource;
use crate::theme::DEFAULT_OBJECT_COLORS;

fn default_true() -> bool {
    true
}

fn default_text_scale() -> f32 {
    1.15
}

fn default_horizon_opacity() -> f32 {
    0.55
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TimezoneMode {
    /// Use the selected observing site's UTC offset (ideal for remote observatories).
    #[default]
    SiteTimezone,
    /// Use this computer's local system clock timezone.
    LocalTimezone,
    /// Display all times in Coordinated Universal Time (UTC).
    Utc,
    /// Use a manual custom UTC offset.
    Custom,
}

impl TimezoneMode {
    pub fn label(self) -> &'static str {
        match self {
            TimezoneMode::SiteTimezone => "Site Time",
            TimezoneMode::LocalTimezone => "Local PC Time",
            TimezoneMode::Utc => "UTC",
            TimezoneMode::Custom => "Custom UTC",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedLocation {
    pub name: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub tz_offset_hours: f32,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub horizon: HorizonProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetObject {
    pub name: String,
    pub common_name: Option<String>,
    pub obj_type: String,
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub color: [u8; 3],
    pub visible: bool,
    pub source: LookupSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayOptions {
    #[serde(default = "default_true")]
    pub show_altitude_rings: bool,
    #[serde(default = "default_true")]
    pub show_min_altitude_ring: bool,
    pub min_altitude_deg: f64,
    #[serde(default = "default_true")]
    pub show_meridian_line: bool,
    #[serde(default = "default_true")]
    pub show_polaris: bool,
    #[serde(default = "default_true")]
    pub show_moon_path: bool,
    #[serde(default = "default_true")]
    pub show_hourly_markers: bool,
    #[serde(default = "default_true")]
    pub show_transit_markers: bool,
    #[serde(default = "default_true")]
    pub show_twilight_arcs: bool,
    #[serde(default = "default_true")]
    pub dynamic_sky_brightness: bool,
    #[serde(default)]
    pub red_night_vision: bool,
    #[serde(default = "default_text_scale")]
    pub text_scale: f32,
    #[serde(default = "default_true")]
    pub use_24h_time: bool,
    #[serde(default)]
    pub timezone_mode: TimezoneMode,
    pub custom_tz_offset_hours: f32,
    #[serde(default = "default_true")]
    pub show_custom_horizon: bool,
    #[serde(default = "default_horizon_opacity")]
    pub horizon_opacity: f32,
    #[serde(default = "default_true")]
    pub use_horizon_for_rise_set: bool,
    #[serde(default = "default_true")]
    pub online_lookup_enabled: bool,
    #[serde(default)]
    pub show_col_transit: bool,
    #[serde(default)]
    pub show_col_at_time: bool,
    #[serde(default)]
    pub show_col_dark_hours: bool,
    #[serde(default = "default_true")]
    pub show_col_moon_angle: bool,
    #[serde(default = "default_true")]
    pub check_updates_on_startup: bool,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        let local_hrs = Local::now().offset().local_minus_utc() as f32 / 3600.0;
        Self {
            show_altitude_rings: true,
            show_min_altitude_ring: true,
            min_altitude_deg: 20.0,
            show_meridian_line: true,
            show_polaris: true,
            show_moon_path: true,
            show_hourly_markers: true,
            show_transit_markers: true,
            show_twilight_arcs: true,
            dynamic_sky_brightness: true,
            red_night_vision: false,
            text_scale: default_text_scale(),
            use_24h_time: true,
            timezone_mode: TimezoneMode::SiteTimezone,
            custom_tz_offset_hours: local_hrs,
            show_custom_horizon: true,
            horizon_opacity: default_horizon_opacity(),
            use_horizon_for_rise_set: true,
            online_lookup_enabled: true,
            show_col_transit: false,
            show_col_at_time: false,
            show_col_dark_hours: false,
            show_col_moon_angle: true,
            check_updates_on_startup: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowState {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub lat_deg: f64,
    pub lon_deg: f64,
    #[serde(default)]
    pub site_tz_offset_hours: f32,
    #[serde(default)]
    pub active_horizon: HorizonProfile,
    pub selected_location: Option<String>,
    pub saved_locations: Vec<SavedLocation>,
    pub options: DisplayOptions,
    pub targets: Vec<TargetObject>,
    pub next_color_idx: usize,
    #[serde(default)]
    pub window: WindowState,
    #[serde(default)]
    pub last_seen_version: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let local_hrs = Local::now().offset().local_minus_utc() as f32 / 3600.0;
        Self {
            lat_deg: 40.0,
            lon_deg: -75.0,
            site_tz_offset_hours: local_hrs,
            active_horizon: HorizonProfile::Flat,
            selected_location: Some("Home Site (40°N, 75°W)".to_string()),
            saved_locations: vec![
                SavedLocation {
                    name: "Home Site (40°N, 75°W)".to_string(),
                    lat_deg: 40.0,
                    lon_deg: -75.0,
                    tz_offset_hours: local_hrs,
                    notes: "Default local site".to_string(),
                    horizon: HorizonProfile::Flat,
                },
                SavedLocation {
                    name: "Cherry Springs, PA".to_string(),
                    lat_deg: 41.6626,
                    lon_deg: -77.8232,
                    tz_offset_hours: -5.0,
                    notes: "Dark Sky Park".to_string(),
                    horizon: HorizonProfile::Uniform(10.0),
                },
                SavedLocation {
                    name: "New Mexico Skies".to_string(),
                    lat_deg: 32.9030,
                    lon_deg: -105.5289,
                    tz_offset_hours: -7.0,
                    notes: "Mayhill, NM remote observatory".to_string(),
                    horizon: HorizonProfile::Uniform(10.0),
                },
                SavedLocation {
                    name: "Rio Hurtado, Chile".to_string(),
                    lat_deg: -30.4711,
                    lon_deg: -70.7654,
                    tz_offset_hours: -3.0,
                    notes: "Southern Hemisphere remote observatory".to_string(),
                    horizon: HorizonProfile::Uniform(10.0),
                },
                SavedLocation {
                    name: "Nerpio, Spain".to_string(),
                    lat_deg: 38.1656,
                    lon_deg: -2.3267,
                    tz_offset_hours: 1.0,
                    notes: "AstroCamp remote observatory".to_string(),
                    horizon: HorizonProfile::Uniform(10.0),
                },
            ],
            options: DisplayOptions::default(),
            targets: vec![
                TargetObject {
                    name: "M31".to_string(),
                    common_name: Some("Andromeda Galaxy".to_string()),
                    obj_type: "G".to_string(),
                    ra_deg: 10.68479,
                    dec_deg: 41.26906,
                    color: DEFAULT_OBJECT_COLORS[0],
                    visible: true,
                    source: LookupSource::OfflineCatalog,
                },
                TargetObject {
                    name: "M42".to_string(),
                    common_name: Some("Orion Nebula".to_string()),
                    obj_type: "Cl+N".to_string(),
                    ra_deg: 83.81867,
                    dec_deg: -5.38967,
                    color: DEFAULT_OBJECT_COLORS[1],
                    visible: true,
                    source: LookupSource::OfflineCatalog,
                },
                TargetObject {
                    name: "M45".to_string(),
                    common_name: Some("Pleiades".to_string()),
                    obj_type: "OCl".to_string(),
                    ra_deg: 56.75,
                    dec_deg: 24.1167,
                    color: DEFAULT_OBJECT_COLORS[2],
                    visible: true,
                    source: LookupSource::OfflineCatalog,
                },
            ],
            next_color_idx: 3,
            window: WindowState::default(),
            last_seen_version: None,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        if let Some(dirs) = directories::ProjectDirs::from("", "", "SkyPath") {
            dirs.config_dir().join("config.json")
        } else {
            PathBuf::from("skypath_config.json")
        }
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&text) {
                cfg.options.text_scale = cfg.options.text_scale.clamp(0.85, 1.60);
                cfg.options.horizon_opacity = cfg.options.horizon_opacity.clamp(0.0, 1.0);
                // If upgrading from older config where site_tz_offset_hours defaulted to 0.0, sync from selected location
                if let Some(ref sel) = cfg.selected_location {
                    if let Some(loc) = cfg.saved_locations.iter().find(|l| &l.name == sel) {
                        cfg.site_tz_offset_hours = loc.tz_offset_hours;
                        cfg.active_horizon = loc.horizon.clone();
                    }
                }
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, json);
        }
    }

    pub fn effective_tz_offset_secs_for_date(&self, date: NaiveDate) -> i32 {
        match self.options.timezone_mode {
            TimezoneMode::SiteTimezone => (self.site_tz_offset_hours * 3600.0).round() as i32,
            TimezoneMode::LocalTimezone => {
                if let Some(naive_dt) = date.and_hms_opt(22, 0, 0) {
                    if let Some(local_dt) = Local.from_local_datetime(&naive_dt).earliest() {
                        return local_dt.offset().local_minus_utc();
                    }
                }
                Local::now().offset().local_minus_utc()
            }
            TimezoneMode::Utc => 0,
            TimezoneMode::Custom => (self.options.custom_tz_offset_hours * 3600.0).round() as i32,
        }
    }

    pub fn tz_abbrev(&self, date: NaiveDate) -> String {
        let secs = self.effective_tz_offset_secs_for_date(date);
        let site_coords = match self.options.timezone_mode {
            TimezoneMode::SiteTimezone => Some((self.lat_deg, self.lon_deg)),
            _ => None,
        };
        format_tz_abbrev(secs, date, site_coords)
    }

    pub fn apply_location(&mut self, loc: &SavedLocation) {
        self.lat_deg = loc.lat_deg;
        self.lon_deg = loc.lon_deg;
        self.site_tz_offset_hours = loc.tz_offset_hours;
        self.active_horizon = loc.horizon.clone();
        self.selected_location = Some(loc.name.clone());
    }

    pub fn effective_horizon(&self) -> HorizonProfile {
        if self.options.use_horizon_for_rise_set {
            self.active_horizon.clone()
        } else {
            HorizonProfile::Flat
        }
    }

    pub fn next_color(&mut self) -> [u8; 3] {
        let color = DEFAULT_OBJECT_COLORS[self.next_color_idx % DEFAULT_OBJECT_COLORS.len()];
        self.next_color_idx += 1;
        color
    }
}
