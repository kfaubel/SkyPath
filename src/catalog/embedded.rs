use std::collections::HashMap;

use crate::astro::Equatorial;

const RAW_CATALOG: &str = include_str!("../../data/dso_catalog.csv");

#[derive(Debug, Clone)]
pub struct CatalogEntry {
    /// Primary catalog designation (e.g. "NGC0224", "IC1805", "B033")
    pub catalog_id: String,
    /// Display designation (e.g. "M31", "NGC 7000", "IC 1805")
    pub display_id: String,
    /// Messier designation if any (e.g. "M31")
    pub messier: Option<String>,
    pub obj_type: String,
    pub constellation: String,
    pub eq_j2000: Equatorial,
    pub mag: Option<f32>,
    pub common_names: Vec<String>,
}

impl CatalogEntry {
    pub fn primary_label(&self) -> String {
        if let Some(common) = self.common_names.first() {
            format!("{} ({})", self.display_id, common)
        } else {
            self.display_id.clone()
        }
    }
}

pub struct EmbeddedCatalog {
    pub entries: Vec<CatalogEntry>,
    /// Normalized identifier -> index in `entries`
    by_norm_id: HashMap<String, usize>,
}

/// Normalize a catalog identifier such as "M 031", "Messier 31", "ngc 0224", "ic1805"
/// into a canonical compact key like "M31", "NGC224", "IC1805".
pub fn normalize_catalog_key(raw: &str) -> String {
    let s = raw.trim().to_uppercase();
    let s = if let Some(rest) = s.strip_prefix("MESSIER") {
        format!("M{}", rest.trim())
    } else if let Some(rest) = s.strip_prefix("BARNARD") {
        format!("B{}", rest.trim())
    } else if let Some(rest) = s.strip_prefix("CALDWELL") {
        format!("C{}", rest.trim())
    } else {
        s
    };

    // Strip spaces/hyphens between prefix and digits, and strip leading zeros in pure numeric suffixes
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    for prefix in ["NGC", "IC", "M", "B", "C"] {
        if let Some(rest) = compact.strip_prefix(prefix) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                let num: u32 = rest.parse().unwrap_or(0);
                if num > 0 {
                    return format!("{prefix}{num}");
                }
            }
        }
    }
    compact
}

fn format_display_id(raw_id: &str, messier: Option<&str>) -> String {
    if let Some(m) = messier {
        return m.to_string();
    }
    for prefix in ["NGC", "IC"] {
        if let Some(rest) = raw_id.strip_prefix(prefix) {
            if let Ok(num) = rest.parse::<u32>() {
                return format!("{prefix} {num}");
            }
        }
    }
    if let Some(rest) = raw_id.strip_prefix('B') {
        if let Ok(num) = rest.parse::<u32>() {
            return format!("B {num}");
        }
    }
    if let Some(rest) = raw_id.strip_prefix('C') {
        if let Ok(num) = rest.parse::<u32>() {
            return format!("C {num}");
        }
    }
    raw_id.to_string()
}

/// Popular astrophotography & visual common names that OpenNGC sometimes leaves blank.
fn extra_common_names(norm_id: &str) -> &'static [&'static str] {
    match norm_id {
        "IC1805" => &["Heart Nebula"],
        "IC1848" => &["Soul Nebula"],
        "IC1396" => &["Elephant's Trunk Nebula"],
        "IC5070" => &["Pelican Nebula"],
        "IC405" => &["Flaming Star Nebula"],
        "IC443" => &["Jellyfish Nebula"],
        "IC2118" => &["Witch Head Nebula"],
        "IC2177" => &["Seagull Nebula"],
        "IC434" => &["Horsehead Region"],
        "NGC2244" => &["Rosette Nebula Cluster"],
        "NGC2237" => &["Rosette Nebula"],
        "NGC6960" => &["Western Veil Nebula", "Witch's Broom Nebula"],
        "NGC6992" => &["Eastern Veil Nebula"],
        "NGC1499" => &["California Nebula"],
        "NGC281" => &["Pacman Nebula"],
        "NGC7380" => &["Wizard Nebula"],
        "NGC7635" => &["Bubble Nebula"],
        "NGC7023" => &["Iris Nebula"],
        "NGC6888" => &["Crescent Nebula"],
        "NGC2024" => &["Flame Nebula"],
        "NGC2264" => &["Cone Nebula", "Christmas Tree Cluster"],
        "NGC7293" => &["Helix Nebula"],
        "NGC5866" => &["Spindle Galaxy"],
        "NGC891" => &["Silver Sliver Galaxy"],
        "NGC4565" => &["Needle Galaxy"],
        "NGC6946" => &["Fireworks Galaxy"],
        "NGC253" => &["Sculptor Galaxy"],
        "NGC5128" => &["Centaurus A"],
        "NGC5139" => &["Omega Centauri"],
        "NGC104" => &["47 Tucanae"],
        "NGC3372" => &["Carina Nebula"],
        "NGC2070" => &["Tarantula Nebula"],
        _ => &[],
    }
}

impl EmbeddedCatalog {
    pub fn load() -> Self {
        let mut entries = Vec::with_capacity(13500);
        let mut by_norm_id = HashMap::with_capacity(14000);

        for line in RAW_CATALOG.lines().skip(1) {
            let mut cols = line.split('|');
            let Some(name) = cols.next() else { continue };
            let Some(messier_raw) = cols.next() else { continue };
            let Some(obj_type) = cols.next() else { continue };
            let Some(constellation) = cols.next() else { continue };
            let Some(ra_str) = cols.next() else { continue };
            let Some(dec_str) = cols.next() else { continue };
            let Some(mag_str) = cols.next() else { continue };
            let common_raw = cols.next().unwrap_or("");

            let Ok(ra_deg) = ra_str.parse::<f64>() else { continue };
            let Ok(dec_deg) = dec_str.parse::<f64>() else { continue };
            let mag = mag_str.parse::<f32>().ok();

            let norm_primary = normalize_catalog_key(name);
            let mut messier = if messier_raw.is_empty() {
                None
            } else {
                Some(messier_raw.to_string())
            };
            // OpenNGC intentionally omits M102; map NGC5866 -> M102 for user convenience.
            if norm_primary == "NGC5866" && messier.is_none() {
                messier = Some("M102".to_string());
            }

            let mut common_names: Vec<String> = common_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();

            for &extra in extra_common_names(&norm_primary) {
                if !common_names
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(extra))
                {
                    common_names.push(extra.to_string());
                }
            }

            let display_id = format_display_id(name, messier.as_deref());
            let idx = entries.len();

            by_norm_id.insert(norm_primary.clone(), idx);
            if let Some(ref m) = messier {
                by_norm_id.insert(normalize_catalog_key(m), idx);
            }

            entries.push(CatalogEntry {
                catalog_id: name.to_string(),
                display_id,
                messier,
                obj_type: obj_type.to_string(),
                constellation: constellation.to_string(),
                eq_j2000: Equatorial { ra_deg, dec_deg },
                mag,
                common_names,
            });
        }

        // Ensure M45 (Pleiades) is always available even if catalog uses Mel022
        if !by_norm_id.contains_key("M45") {
            let idx = entries.len();
            by_norm_id.insert("M45".to_string(), idx);
            entries.push(CatalogEntry {
                catalog_id: "M045".to_string(),
                display_id: "M45".to_string(),
                messier: Some("M45".to_string()),
                obj_type: "OCl".to_string(),
                constellation: "Tau".to_string(),
                eq_j2000: Equatorial {
                    ra_deg: 56.75,
                    dec_deg: 24.1167,
                },
                mag: Some(1.6),
                common_names: vec!["Pleiades".to_string(), "Seven Sisters".to_string()],
            });
        }

        Self {
            entries,
            by_norm_id,
        }
    }

    /// Exact match by catalog identifier (e.g. "M31", "NGC 7000", "IC1805") or exact common name.
    pub fn find_exact(&self, query: &str) -> Option<&CatalogEntry> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }
        let norm = normalize_catalog_key(trimmed);
        if let Some(&idx) = self.by_norm_id.get(&norm) {
            return Some(&self.entries[idx]);
        }
        let q_lower = trimmed.to_lowercase();
        self.entries.iter().find(|e| {
            e.common_names
                .iter()
                .any(|c| c.to_lowercase() == q_lower)
        })
    }

    /// Ranked autocomplete search returning up to `limit` best matches.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&CatalogEntry> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let norm = normalize_catalog_key(trimmed);
        let q_lower = trimmed.to_lowercase();

        let mut scored: Vec<(i32, f32, usize)> = Vec::new();

        for (idx, e) in self.entries.iter().enumerate() {
            let e_norm = normalize_catalog_key(&e.catalog_id);
            let m_norm = e.messier.as_deref().map(normalize_catalog_key);

            let mut score = 0i32;

            if e_norm == norm || m_norm.as_deref() == Some(norm.as_str()) {
                score = 1000;
            } else if m_norm
                .as_deref()
                .map(|m| m.starts_with(&norm))
                .unwrap_or(false)
            {
                score = 700;
            } else if e_norm.starts_with(&norm) {
                score = 600;
            } else if e
                .common_names
                .iter()
                .any(|c| c.to_lowercase() == q_lower)
            {
                score = 950;
            } else if e
                .common_names
                .iter()
                .any(|c| c.to_lowercase().starts_with(&q_lower))
            {
                score = 650;
            } else if q_lower.len() >= 2
                && e.common_names
                    .iter()
                    .any(|c| c.to_lowercase().contains(&q_lower))
            {
                score = 400;
            } else if norm.len() >= 3 && e_norm.contains(&norm) {
                score = 250;
            }

            if score > 0 {
                if e.messier.is_some() {
                    score += 40;
                }
                if !e.common_names.is_empty() {
                    score += 20;
                }
                let mag_sort = e.mag.unwrap_or(20.0);
                scored.push((score, mag_sort, idx));
            }
        }

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        });

        scored
            .into_iter()
            .take(limit)
            .map(|(_, _, idx)| &self.entries[idx])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedded_catalog_resolves_messier_ngc_common() {
        let cat = EmbeddedCatalog::load();
        assert!(cat.entries.len() > 13000);

        let m31 = cat.find_exact("M 31").expect("M31");
        assert!((m31.eq_j2000.ra_deg - 10.68479).abs() < 0.01);
        assert!((m31.eq_j2000.dec_deg - 41.26906).abs() < 0.01);

        let andromeda = cat.find_exact("Andromeda Galaxy").expect("Andromeda");
        assert_eq!(andromeda.display_id, "M31");

        let heart = cat.find_exact("Heart Nebula").expect("Heart Nebula");
        assert_eq!(heart.display_id, "IC 1805");

        let ngc7000 = cat.find_exact("ngc7000").expect("NGC 7000");
        assert_eq!(ngc7000.display_id, "NGC 7000");

        let m102 = cat.find_exact("M102").expect("M102");
        assert_eq!(m102.catalog_id, "NGC5866");
    }
}
