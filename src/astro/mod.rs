pub mod coords;
pub mod events;
pub mod horizon;
pub mod lunar;
pub mod solar;
pub mod time;

pub use coords::{
    airmass, angular_separation_deg, eq_to_horiz, format_dec, format_ra, precess_j2000_to_jnow,
    Equatorial, Horizontal, POLARIS_J2000,
};
pub use events::{
    compute_moon_ephemeris, compute_object_ephemeris, MoonEphemeris, ObjectEphemeris, TrackPoint,
};
pub use horizon::{parse_hrz, HorizonProfile};
pub use lunar::moon_info;
pub use solar::{compute_night_window, sky_phase_label, sun_horizontal, NightWindow};
pub use time::lmst_deg;

/// Normalize an angle in degrees into `[0.0, 360.0)`.
pub fn normalize_deg(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}
