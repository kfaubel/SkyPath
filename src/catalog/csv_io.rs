use crate::astro::{format_dec, format_ra};
use crate::catalog::{EmbeddedCatalog, LookupSource, ResolvedObject};
use crate::config::TargetObject;

/// Parse a single CSV line handling double-quoted fields and escaped `""` quotes.
fn parse_csv_row(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else if ch == '"' && cur.trim().is_empty() {
            cur.clear();
            in_quotes = true;
        } else if ch == ',' {
            fields.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur.trim().to_string());
    fields
}

/// Escape a CSV field if it contains commas, quotes, or newlines.
fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Parse an RA string into degrees `[0, 360)`.
/// Supports:
/// - Telescopius format: `00hr 42' 44"`, `00hr 42m 44s`, `00h 42m 44.3s`
/// - Colon format: `00:42:44.3`
/// - Space-separated HMS: `00 42 44.3`
/// - Decimal degrees (e.g. `10.68479` or `10.68479°`) or decimal hours (`0.712h`)
pub fn parse_ra_deg(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    let lower = s.to_lowercase();
    let has_hms_marker = lower.contains("hr")
        || lower.contains('h')
        || lower.contains(':')
        || lower.contains('\'')
        || lower.contains('"');

    // Extract numeric components
    let nums: Vec<f64> = s
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f64>().ok())
        .collect();

    if nums.is_empty() {
        return None;
    }

    if nums.len() >= 2 {
        let h = nums[0];
        let m = nums.get(1).copied().unwrap_or(0.0);
        let sec = nums.get(2).copied().unwrap_or(0.0);
        let deg = (h + m / 60.0 + sec / 3600.0) * 15.0;
        if (0.0..=360.0).contains(&deg) {
            return Some(deg.rem_euclid(360.0));
        }
        return None;
    }

    // Single numeric value
    let v = nums[0];
    if has_hms_marker && v <= 24.0 && v >= 0.0 {
        Some((v * 15.0).rem_euclid(360.0))
    } else if (0.0..=360.0).contains(&v) {
        Some(v.rem_euclid(360.0))
    } else {
        None
    }
}

/// Parse a Declination string into degrees `[-90, +90]`.
/// Supports:
/// - Telescopius format: `+41º 16' 09"`, `-05° 23' 23"`, `+41d 16m 09s`
/// - Colon format: `+41:16:09`, `-05:23:23`
/// - Space-separated DMS: `+41 16 09`
/// - Decimal degrees: `41.26906`, `-5.38967`
pub fn parse_dec_deg(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    let neg = s.starts_with('-') || s.starts_with('−');
    let nums: Vec<f64> = s
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f64>().ok())
        .collect();

    if nums.is_empty() {
        return None;
    }

    let mag = if nums.len() >= 2 {
        let d = nums[0];
        let m = nums.get(1).copied().unwrap_or(0.0);
        let sec = nums.get(2).copied().unwrap_or(0.0);
        d + m / 60.0 + sec / 3600.0
    } else {
        nums[0]
    };

    let signed = if neg { -mag } else { mag };
    if (-90.0..=90.0).contains(&signed) {
        Some(signed)
    } else {
        None
    }
}

/// Import objects from a Telescopius Observing List CSV, Telescopius Mosaic/Simulator CSV,
/// SkyPath exported CSV, or plain 1-name-per-line list.
pub fn parse_object_list_csv(
    contents: &str,
    catalog: &EmbeddedCatalog,
) -> Result<Vec<ResolvedObject>, String> {
    // Strip UTF-8 BOM if present
    let clean = contents.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = clean
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    if lines.is_empty() {
        return Err("File is empty.".to_string());
    }

    let first_row = parse_csv_row(lines[0]);
    let headers_lower: Vec<String> = first_row.iter().map(|h| h.to_lowercase()).collect();

    let find_col = |pred: &dyn Fn(&str) -> bool| -> Option<usize> {
        headers_lower.iter().position(|h| pred(h.as_str()))
    };

    let ra_col = find_col(&|h| {
        h == "ra"
            || h.starts_with("ra ")
            || h.starts_with("ra(")
            || h.contains("right ascension")
    });
    let dec_col = find_col(&|h| {
        h == "dec"
            || h.starts_with("dec ")
            || h.starts_with("dec(")
            || h.contains("declination")
    });
    let name_col = find_col(&|h| {
        h.contains("catalogue entry")
            || h.contains("catalog entry")
            || h == "pane"
            || h == "name"
            || h == "object"
            || h == "target"
            || h == "target name"
    });
    let common_col = find_col(&|h| h.contains("familiar name") || h.contains("common name"));
    let type_col = find_col(&|h| h == "type" || h == "object type");

    let has_header = ra_col.is_some() || dec_col.is_some() || name_col.is_some();

    let mut out = Vec::new();
    let start_idx = if has_header { 1 } else { 0 };

    for line in &lines[start_idx..] {
        let cols = parse_csv_row(line);
        if cols.is_empty() {
            continue;
        }

        // Case 1: Headered CSV with RA & Dec columns (Telescopius Observing List, Mosaic, SkyPath CSV)
        if let (Some(rc), Some(dc)) = (ra_col, dec_col) {
            let ra_str = cols.get(rc).map(|s| s.as_str()).unwrap_or("");
            let dec_str = cols.get(dc).map(|s| s.as_str()).unwrap_or("");

            let raw_name = name_col
                .and_then(|c| cols.get(c))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let raw_common = common_col
                .and_then(|c| cols.get(c))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let obj_type = type_col
                .and_then(|c| cols.get(c))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "DSO".to_string());

            if let (Some(ra_deg), Some(dec_deg)) = (parse_ra_deg(ra_str), parse_dec_deg(dec_str)) {
                let name = raw_name
                    .or_else(|| raw_common.clone())
                    .unwrap_or_else(|| format!("Target {}", out.len() + 1));
                let common_name = raw_common.filter(|c| !c.eq_ignore_ascii_case(&name));
                out.push(ResolvedObject {
                    name,
                    common_name,
                    obj_type,
                    ra_deg,
                    dec_deg,
                    source: LookupSource::OfflineCatalog,
                });
                continue;
            }
        }

        // Case 2: Name-only CSV or plain text list — resolve via embedded offline catalog
        let candidate = name_col
            .and_then(|c| cols.get(c))
            .or_else(|| cols.first())
            .map(|s| s.trim())
            .unwrap_or("");
        if !candidate.is_empty() {
            if let Some(entry) = catalog.find_exact(candidate) {
                out.push(ResolvedObject::from(entry));
            }
        }
    }

    if out.is_empty() {
        return Err(
            "No valid objects found. Expected Telescopius CSV (Catalogue Entry, Right Ascension, Declination) or object names."
                .to_string(),
        );
    }

    Ok(out)
}

/// Export SkyPath's object list in Telescopius / N.I.N.A.-compatible CSV format.
pub fn export_object_list_csv(targets: &[TargetObject]) -> String {
    let mut out = String::new();
    out.push_str("Catalogue Entry,Familiar Name,Type,Right Ascension,Declination\r\n");
    for t in targets {
        let common = t.common_name.as_deref().unwrap_or("");
        let ra = format_ra(t.ra_deg);
        let dec = format_dec(t.dec_deg);
        out.push_str(&format!(
            "{},{},{},{},{}\r\n",
            csv_escape(&t.name),
            csv_escape(common),
            csv_escape(&t.obj_type),
            csv_escape(&ra),
            csv_escape(&dec),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::EmbeddedCatalog;

    #[test]
    fn test_parse_telescopius_observing_list_csv() {
        let csv = "\
Catalogue Entry,Familiar Name,Alternative Entries,Type,Constellation,Right Ascension,Declination,Magnitude
M 31,Andromeda Galaxy,\"NGC 224, UGC 454\",Galaxy,And,00hr 42' 44\",+41º 16' 09\",3.4
M 42,Orion Nebula,NGC 1976,Nebula,Ori,05hr 35' 16\",-05º 23' 23\",4.0
";
        let cat = EmbeddedCatalog::load();
        let objs = parse_object_list_csv(csv, &cat).expect("parse telescopius csv");
        assert_eq!(objs.len(), 2);
        assert_eq!(objs[0].name, "M 31");
        assert_eq!(objs[0].common_name.as_deref(), Some("Andromeda Galaxy"));
        assert!((objs[0].ra_deg - 10.6833).abs() < 0.02);
        assert!((objs[0].dec_deg - 41.269).abs() < 0.02);
        assert_eq!(objs[1].name, "M 42");
        assert!((objs[1].dec_deg - (-5.3897)).abs() < 0.02);
    }

    #[test]
    fn test_parse_telescopius_mosaic_and_roundtrip_export() {
        let mosaic = "\
Pane,RA,DEC,Position Angle (East)
Pane 1,20hr 58' 54\",+44º 19' 48\",12.5
Pane 2,21hr 02' 10\",+44º 20' 00\",12.5
";
        let cat = EmbeddedCatalog::load();
        let objs = parse_object_list_csv(mosaic, &cat).expect("parse mosaic");
        assert_eq!(objs.len(), 2);
        assert_eq!(objs[0].name, "Pane 1");
        assert!((objs[0].ra_deg - 314.725).abs() < 0.05);

        // Export and re-import roundtrip
        let targets: Vec<TargetObject> = objs
            .iter()
            .map(|o| TargetObject {
                name: o.name.clone(),
                common_name: o.common_name.clone(),
                obj_type: o.obj_type.clone(),
                ra_deg: o.ra_deg,
                dec_deg: o.dec_deg,
                color: [80, 200, 255],
                visible: true,
                source: o.source,
            })
            .collect();
        let exported = export_object_list_csv(&targets);
        let reimported = parse_object_list_csv(&exported, &cat).expect("reimport ok");
        assert_eq!(reimported.len(), 2);
        assert!((reimported[0].ra_deg - targets[0].ra_deg).abs() < 0.02);
        assert!((reimported[0].dec_deg - targets[0].dec_deg).abs() < 0.02);
    }
}
