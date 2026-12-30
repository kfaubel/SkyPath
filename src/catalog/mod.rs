pub mod csv_io;
pub mod embedded;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::astro::Equatorial;
pub use embedded::{CatalogEntry, EmbeddedCatalog};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedObject {
    pub name: String,
    pub common_name: Option<String>,
    pub obj_type: String,
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub source: LookupSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LookupSource {
    OfflineCatalog,
    OnlineCache,
    SimbadSesame,
}

impl LookupSource {
    pub fn label(self) -> &'static str {
        match self {
            LookupSource::OfflineCatalog => "Offline",
            LookupSource::OnlineCache => "Cached",
            LookupSource::SimbadSesame => "SIMBAD",
        }
    }
}

/// Persistent cache of previously resolved online CDS Sesame / SIMBAD queries.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct OnlineCache {
    pub entries: HashMap<String, ResolvedObject>,
}

impl OnlineCache {
    pub fn cache_path() -> PathBuf {
        if let Some(dirs) = directories::ProjectDirs::from("", "", "SkyPath") {
            dirs.cache_dir().join("sesame_cache.json")
        } else {
            PathBuf::from("skypath_sesame_cache.json")
        }
    }

    pub fn load() -> Self {
        let path = Self::cache_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(cache) = serde_json::from_str::<Self>(&text) {
                return cache;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::cache_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, json);
        }
    }

    pub fn get(&self, query: &str) -> Option<ResolvedObject> {
        let key = query.trim().to_lowercase();
        self.entries.get(&key).cloned().map(|mut obj| {
            obj.source = LookupSource::OnlineCache;
            obj
        })
    }

    pub fn insert(&mut self, query: &str, obj: ResolvedObject) {
        let key = query.trim().to_lowercase();
        self.entries.insert(key, obj);
        self.save();
    }
}

impl From<&CatalogEntry> for ResolvedObject {
    fn from(e: &CatalogEntry) -> Self {
        Self {
            name: e.display_id.clone(),
            common_name: e.common_names.first().cloned(),
            obj_type: e.obj_type.clone(),
            ra_deg: e.eq_j2000.ra_deg,
            dec_deg: e.eq_j2000.dec_deg,
            source: LookupSource::OfflineCatalog,
        }
    }
}

/// Percent-encode a query component for CDS Sesame URL.
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Query CDS Sesame (SIMBAD/NED/VizieR name resolver) over HTTPS.
/// Intended to be invoked on a background thread so the UI never blocks.
pub fn resolve_online_sesame(query: &str) -> Result<ResolvedObject, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("Empty object name".to_string());
    }

    let url = format!(
        "https://cdsweb.u-strasbg.fr/cgi-bin/nph-sesame/-oI/A?{}",
        url_encode(trimmed)
    );

    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(10))
        .build();

    let body = agent
        .get(&url)
        .set("User-Agent", "SkyPath/0.1 (Astronomy Night Planner)")
        .call()
        .map_err(|e| format!("Online lookup failed: {e}"))?
        .into_string()
        .map_err(|e| format!("Failed to read Sesame response: {e}"))?;

    parse_sesame_response(trimmed, &body)
}

/// Parse plain-text CDS Sesame output (`%J <ra_deg> <dec_deg>`, `%I.0 <name>`, `%C.0 <otype>`).
pub fn parse_sesame_response(query: &str, body: &str) -> Result<ResolvedObject, String> {
    let mut ra_dec: Option<Equatorial> = None;
    let mut canonical: Option<String> = None;
    let mut obj_type = String::from("DSO");

    for line in body.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("%J ") {
            let mut parts = rest.split_whitespace();
            if let (Some(ra_s), Some(dec_s)) = (parts.next(), parts.next()) {
                if let (Ok(ra_deg), Ok(dec_deg)) = (ra_s.parse::<f64>(), dec_s.parse::<f64>()) {
                    ra_dec = Some(Equatorial { ra_deg, dec_deg });
                }
            }
        } else if let Some(rest) = line.strip_prefix("%I.0 ") {
            let name = rest.trim();
            if !name.is_empty() {
                canonical = Some(name.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("%C.0 ") {
            let t = rest.trim();
            if !t.is_empty() {
                obj_type = t.to_string();
            }
        }
    }

    let eq = ra_dec.ok_or_else(|| format!("Object '{query}' not found in SIMBAD/Sesame"))?;

    let display_name = query.trim().to_string();
    let common = canonical.filter(|c| !c.eq_ignore_ascii_case(&display_name));

    Ok(ResolvedObject {
        name: display_name,
        common_name: common,
        obj_type,
        ra_deg: eq.ra_deg,
        dec_deg: eq.dec_deg,
        source: LookupSource::SimbadSesame,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_sesame_response() {
        let sample = "\
# Sh2-101\t#Q1698412\n\
#=S=Simbad (CDS, via client/server):\t1  26ms\n\
%C.0 HII\n\
%J 299.9583333 +35.2761111 = 19 59 50.00  +35 16 34.0\n\
%I.0 SH 2-101\n";
        let res = parse_sesame_response("Sh2-101", sample).expect("parse ok");
        assert!((res.ra_deg - 299.9583333).abs() < 1e-5);
        assert!((res.dec_deg - 35.2761111).abs() < 1e-5);
        assert_eq!(res.obj_type, "HII");
        assert_eq!(res.source, LookupSource::SimbadSesame);
    }
}
