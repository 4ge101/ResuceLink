use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

use chrono::Local;

use crate::protocol::{
    is_valid_device_id, is_valid_request_id, EmergencyRequest, EmergencyType, RadioAckStatus,
};

const CSV_HEADERS: [&str; 5] = [
    "timestamp",
    "device_id",
    "request_id",
    "emergency_type",
    "rssi",
];

#[derive(Debug, Default)]
pub struct LoadResult {
    pub requests: Vec<EmergencyRequest>,
    pub warning: Option<String>,
}

/// Persistent local operator preferences (zero external dependencies).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorPrefs {
    pub onboarding_completed: bool,
    pub last_manual_chapter: usize,
    pub last_manual_page: usize,
    pub reduced_motion: bool,
}

impl Default for OperatorPrefs {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            last_manual_chapter: 0,
            last_manual_page: 0,
            reduced_motion: false,
        }
    }
}

pub fn prefs_path_for_log(log_path: &Path) -> PathBuf {
    let dir = log_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    dir.join("operator_prefs.txt")
}

pub fn load_operator_prefs(path: &Path) -> OperatorPrefs {
    let Ok(contents) = fs::read_to_string(path) else {
        return OperatorPrefs::default();
    };
    let mut prefs = OperatorPrefs::default();
    for line in contents.lines() {
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "onboarding_completed" => prefs.onboarding_completed = val == "true",
            "last_manual_chapter" => {
                if let Ok(v) = val.parse::<usize>() {
                    prefs.last_manual_chapter = v;
                }
            }
            "last_manual_page" => {
                if let Ok(v) = val.parse::<usize>() {
                    prefs.last_manual_page = v;
                }
            }
            "reduced_motion" => prefs.reduced_motion = val == "true",
            _ => {}
        }
    }
    prefs
}

pub fn save_operator_prefs(path: &Path, prefs: &OperatorPrefs) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create preferences directory: {err}"))?;
        }
    }
    let body = format!(
        "onboarding_completed={}\nlast_manual_chapter={}\nlast_manual_page={}\nreduced_motion={}\n",
        prefs.onboarding_completed,
        prefs.last_manual_chapter,
        prefs.last_manual_page,
        prefs.reduced_motion
    );
    fs::write(path, body).map_err(|err| format!("Could not save {}: {err}", path.display()))
}

/// Resolves the default history log path to `dashboard/emergency_log.csv`
/// whether the dashboard is launched from `rescue-link/` or `rescue-link/dashboard/`.
pub fn default_log_path() -> PathBuf {
    let dashboard_dir = Path::new("dashboard");
    if dashboard_dir.is_dir() && dashboard_dir.join("Cargo.toml").is_file() {
        dashboard_dir.join("emergency_log.csv")
    } else {
        PathBuf::from("emergency_log.csv")
    }
}

/// Suggests a non-colliding timestamped CSV export path in the given directory.
pub fn suggested_export_path(base_dir: &Path) -> PathBuf {
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let first = base_dir.join(format!("emergency_export_{stamp}.csv"));
    if !first.exists() {
        return first;
    }

    for index in 2..=999 {
        let candidate = base_dir.join(format!("emergency_export_{stamp}_{index}.csv"));
        if !candidate.exists() {
            return candidate;
        }
    }

    base_dir.join(format!("emergency_export_{stamp}_copy.csv"))
}

/// Loads saved requests from CSV. Missing files return an empty list.
/// Damaged rows are skipped while preserving all valid records.
pub fn load_history(path: &Path) -> LoadResult {
    if !path.exists() {
        return LoadResult::default();
    }

    let mut reader = match csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_path(path)
    {
        Ok(reader) => reader,
        Err(err) => {
            return LoadResult {
                requests: Vec::new(),
                warning: Some(format!(
                    "Could not open {}: {err}. Existing file was left untouched.",
                    path.display()
                )),
            };
        }
    };

    let mut requests = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut skipped_rows = 0usize;

    for record in reader.records() {
        let Ok(row) = record else {
            skipped_rows += 1;
            continue;
        };

        if row.len() < 4 {
            skipped_rows += 1;
            continue;
        }

        let timestamp = row.get(0).unwrap_or("").trim();
        let device_id = row.get(1).unwrap_or("").trim();
        let request_id = row.get(2).unwrap_or("").trim();
        let kind_str = row.get(3).unwrap_or("").trim();
        let rssi_str = row.get(4).unwrap_or("").trim();

        let Some(emergency_type) = EmergencyType::parse(kind_str) else {
            skipped_rows += 1;
            continue;
        };

        if timestamp.is_empty()
            || !is_valid_device_id(device_id)
            || !is_valid_request_id(request_id)
        {
            skipped_rows += 1;
            continue;
        }

        let rssi = if rssi_str.is_empty() {
            None
        } else {
            match rssi_str.parse::<i32>() {
                Ok(val) if (-200..=30).contains(&val) => Some(val),
                _ => {
                    skipped_rows += 1;
                    continue;
                }
            }
        };

        if !seen_ids.insert(request_id.to_string()) {
            continue;
        }

        requests.push(EmergencyRequest {
            timestamp: timestamp.to_string(),
            device_id: device_id.to_string(),
            request_id: request_id.to_string(),
            emergency_type,
            rssi,
            snr_tenths: None,
            radio_ack: RadioAckStatus::NotReported,
            reviewed: false,
        });
    }

    let warning = if skipped_rows > 0 {
        Some(format!(
            "Skipped {skipped_rows} damaged row(s) while reading {}. Valid history was preserved.",
            path.display()
        ))
    } else {
        None
    };

    LoadResult { requests, warning }
}

/// Appends one emergency request to the CSV log without overwriting existing history.
pub fn append_request(path: &Path, request: &EmergencyRequest) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create log directory: {err}"))?;
        }
    }

    let needs_header = match fs::metadata(path) {
        Ok(meta) => meta.len() == 0,
        Err(_) => true,
    };

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|err| format!("Could not open {} for appending: {err}", path.display()))?;

    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(file);

    if needs_header {
        writer
            .write_record(CSV_HEADERS)
            .map_err(|err| format!("Could not write CSV header: {err}"))?;
    }

    let rssi_text = request.rssi.map(|v| v.to_string()).unwrap_or_default();
    writer
        .write_record([
            request.timestamp.as_str(),
            request.device_id.as_str(),
            request.request_id.as_str(),
            request.emergency_type.as_str(),
            rssi_text.as_str(),
        ])
        .map_err(|err| format!("Could not write request to CSV: {err}"))?;

    writer
        .flush()
        .map_err(|err| format!("Could not flush CSV log: {err}"))?;

    Ok(())
}

/// Exports the provided requests to a CSV file.
/// Refuses to overwrite an existing file unless `allow_overwrite` is true.
pub fn export_csv(
    path: &Path,
    requests: &[EmergencyRequest],
    allow_overwrite: bool,
) -> Result<usize, String> {
    if path.exists() && !allow_overwrite {
        return Err(format!(
            "File already exists: {}. Pick another name or confirm overwrite.",
            path.display()
        ));
    }

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create export directory: {err}"))?;
        }
    }

    let mut writer = csv::Writer::from_path(path)
        .map_err(|err| format!("Could not create {}: {err}", path.display()))?;

    writer
        .write_record(CSV_HEADERS)
        .map_err(|err| format!("Could not write CSV header: {err}"))?;

    for req in requests {
        let rssi_text = req.rssi.map(|v| v.to_string()).unwrap_or_default();
        writer
            .write_record([
                req.timestamp.as_str(),
                req.device_id.as_str(),
                req.request_id.as_str(),
                req.emergency_type.as_str(),
                rssi_text.as_str(),
            ])
            .map_err(|err| format!("Could not write exported row: {err}"))?;
    }

    writer
        .flush()
        .map_err(|err| format!("Could not finish CSV export: {err}"))?;

    Ok(requests.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn unique_temp_path(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "rescue_link_test_{label}_{}_{}.csv",
            std::process::id(),
            id
        ))
    }

    fn sample_request(id: &str, kind: EmergencyType, rssi: Option<i32>) -> EmergencyRequest {
        EmergencyRequest {
            timestamp: "2026-12-14 21:00:00".to_string(),
            device_id: "NODE01".to_string(),
            request_id: id.to_string(),
            emergency_type: kind,
            rssi,
            snr_tenths: None,
            radio_ack: RadioAckStatus::NotReported,
            reviewed: false,
        }
    }

    #[test]
    fn missing_file_loads_empty_without_warning() {
        let path = unique_temp_path("missing");
        let _ = fs::remove_file(&path);

        let result = load_history(&path);
        assert!(result.requests.is_empty());
        assert!(result.warning.is_none());
    }

    #[test]
    fn append_preserves_history_and_loads_back() {
        let path = unique_temp_path("append");
        let _ = fs::remove_file(&path);

        let first = sample_request("9F3A12C4-0001", EmergencyType::Sos, Some(-68));
        let second = sample_request("9F3A12C4-0002", EmergencyType::Medical, None);

        append_request(&path, &first).unwrap();
        append_request(&path, &second).unwrap();

        let loaded = load_history(&path);
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.requests.len(), 2);
        assert_eq!(loaded.requests[0], first);
        assert_eq!(loaded.requests[1], second);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn damaged_rows_are_skipped_without_losing_valid_records() {
        let path = unique_temp_path("damaged");
        let contents = "\
timestamp,device_id,request_id,emergency_type,rssi
2026-12-14 21:00:00,NODE01,9F3A12C4-0001,SOS,-65
broken_row_only_two_cols,NODE01
2026-12-14 21:01:00,NODE01,9F3A12C4-0002,UNKNOWN,-70
2026-12-14 21:02:00,NODE01,9F3A12C4-0003,MEDICAL,not_a_number
2026-12-14 21:03:00,NODE01,9F3A12C4-0004,MEDICAL,-72
";
        fs::write(&path, contents).unwrap();

        let loaded = load_history(&path);
        assert_eq!(loaded.requests.len(), 2);
        assert!(loaded
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("3 damaged row")));
        assert_eq!(loaded.requests[0].request_id, "9F3A12C4-0001");
        assert_eq!(loaded.requests[1].request_id, "9F3A12C4-0004");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn export_refuses_overwrite_without_permission() {
        let path = unique_temp_path("export");
        let _ = fs::remove_file(&path);

        let rows = vec![sample_request("a82f-1", EmergencyType::Sos, Some(-65))];
        assert_eq!(export_csv(&path, &rows, false).unwrap(), 1);
        assert!(export_csv(&path, &rows, false).is_err());
        assert_eq!(export_csv(&path, &rows, true).unwrap(), 1);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn operator_prefs_round_trip_and_remember_reading_progress() {
        let path = unique_temp_path("prefs").with_extension("txt");
        let _ = fs::remove_file(&path);

        let default_prefs = load_operator_prefs(&path);
        assert!(!default_prefs.onboarding_completed);
        assert_eq!(default_prefs.last_manual_chapter, 0);

        let saved = OperatorPrefs {
            onboarding_completed: true,
            last_manual_chapter: 4,
            last_manual_page: 1,
            reduced_motion: true,
        };
        save_operator_prefs(&path, &saved).unwrap();
        assert_eq!(load_operator_prefs(&path), saved);

        let _ = fs::remove_file(&path);
    }
}
