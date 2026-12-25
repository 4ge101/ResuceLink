use chrono::Local;

/// Handshake line sent by the dashboard when verifying whether a USB serial port is Device B.
pub const DASHBOARD_HANDSHAKE_LINE: &str = "HOST|RESCUE_LINK|DASHBOARD|1\n";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EmergencyType {
    Sos,
    Medical,
}

impl EmergencyType {
    pub fn as_str(self) -> &'static str {
        match self {
            EmergencyType::Sos => "SOS",
            EmergencyType::Medical => "MEDICAL",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "SOS" => Some(EmergencyType::Sos),
            "MEDICAL" => Some(EmergencyType::Medical),
            _ => None,
        }
    }
}

/// Genuine radio acknowledgement status reported by Device B (separate from human review).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RadioAckStatus {
    /// Device B did not report a radio ACK status line for this request.
    #[default]
    NotReported,
    /// Device B explicitly reported transmitting `ACK|<DEVICE_ID>|<REQUEST_ID>` over LoRa.
    ReportedSent,
    /// Device B explicitly reported failing to transmit the LoRa ACK.
    ReportedFailed,
}

impl RadioAckStatus {
    pub fn label(self) -> &'static str {
        match self {
            RadioAckStatus::NotReported => "Not reported",
            RadioAckStatus::ReportedSent => "Radio ACK sent",
            RadioAckStatus::ReportedFailed => "Radio ACK failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingRequest {
    pub device_id: String,
    pub request_id: String,
    pub emergency_type: EmergencyType,
    pub rssi: Option<i32>,
    /// Signal-to-noise ratio in tenths of a dB (e.g. `95` = `9.5 dB`), when reported by `EVENT|...`.
    pub snr_tenths: Option<i16>,
    /// True if Device B flagged this delivery as a duplicate retry (`dup == 1`).
    pub duplicate: bool,
    /// Radio ACK status if reported inline (e.g. `EVENT|...|ack_sent`).
    pub radio_ack: RadioAckStatus,
    /// True when the packet came from Device B's live receiver loop (`EVENT|...`), proving radio init succeeded.
    pub implies_receiver_ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmergencyRequest {
    pub timestamp: String,
    pub device_id: String,
    pub request_id: String,
    pub emergency_type: EmergencyType,
    pub rssi: Option<i32>,
    pub snr_tenths: Option<i16>,
    pub radio_ack: RadioAckStatus,
    pub reviewed: bool,
}

impl EmergencyRequest {
    pub fn from_incoming(incoming: IncomingRequest) -> Self {
        Self {
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            device_id: incoming.device_id,
            request_id: incoming.request_id,
            emergency_type: incoming.emergency_type,
            rssi: incoming.rssi,
            snr_tenths: incoming.snr_tenths,
            radio_ack: incoming.radio_ack,
            reviewed: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceBIdentity {
    pub protocol_version: String,
    pub firmware_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingAckStatus {
    pub device_id: String,
    pub request_id: String,
    pub sent_ok: bool,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedLine {
    /// Handshake identity response or boot banner from Device B:
    /// `HELLO|RESCUE_LINK|DEVICE_B|<PROTO_VER>[|<FW_VER>]`
    /// or `=== RESCUE-LINK Device B (rescue station) ===`
    DeviceBHello(DeviceBIdentity),
    /// Device B firmware version banner line: `Firmware <ver>` (without Device A's `| device id ...`).
    DeviceBFirmware(String),
    /// Forwarded LoRa emergency request from Device A:
    /// `EVENT|<DEVICE_ID>|<REQUEST_ID>|<TYPE>|<RSSI>|<SNR>|<DUP 0/1>|<ACK_SENT 0/1>`
    /// or `REQ|<DEVICE_ID>|<REQUEST_ID>|<TYPE>[|<RSSI>]`
    Request(IncomingRequest),
    /// Receiver radio initialized and listening:
    /// `STATUS|DEVICE_B|READY[|<details>]`, `STATUS|READY[|<details>]`, `READY[|<details>]`,
    /// `[RADIO] SX1278 initialised OK, listening for requests`, or `[RADIO] recovered, listening`
    ReceiverReady(Option<String>),
    /// Other Device B status line:
    /// `STATUS|DEVICE_B|<message>`, `STATUS|<message>`, or Device B radio/fatal log lines
    ReceiverStatus(String),
    /// Periodic Device B USB heartbeat (`HEARTBEAT|DEVICE_B[|<info>]`).
    ReceiverHeartbeat(Option<String>),
    /// Periodic Device B firmware heartbeat (`HB|<uptime s>|<unique requests>`),
    /// emitted only from Device B's active listening loop.
    DeviceBHeartbeat {
        uptime_secs: u64,
        unique_requests: u32,
    },
    /// Genuine radio ACK outcome reported by Device B:
    /// `ACK_SENT|<DEVICE_ID>|<REQUEST_ID>[|OK|FAILED][|<detail>]`
    RadioAck(IncomingAckStatus),
    /// Line started with a RESCUE-LINK request/handshake prefix but failed validation.
    Malformed(String),
    /// Non-protocol debug/boot output or empty line, safely ignored.
    Ignored,
}

/// Validates Device A's device ID rules: 1..=16 characters of [A-Za-z0-9_].
pub fn is_valid_device_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 16 {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// Validates a request ID: 1..=64 printable ASCII characters without spaces or '|'.
pub fn is_valid_request_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_graphic() && *b != b'|')
}

fn is_valid_version_token(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'-' | b'_'))
}

fn clean_line(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_control() || c.is_whitespace() || c == '\u{FFFD}')
}

/// Returns true if a serial line unambiguously identifies RESCUE-LINK Device A (transmitter)
/// rather than Device B (rescue station receiver), so the dashboard never attaches to Device A.
pub fn is_device_a_signature(line: &str) -> bool {
    let trimmed = clean_line(line);
    if trimmed.is_empty() {
        return false;
    }
    trimmed.contains("=== RESCUE-LINK Device A")
        || (trimmed.starts_with("Firmware ") && trimmed.contains("| device id "))
        || trimmed == "[RADIO] SX1278 initialised OK, listening"
        || trimmed.starts_with("[SYS] session ")
        || trimmed == "[SYS] idle, waiting for button press"
        || trimmed == "[SYS] idle"
        || trimmed.starts_with("[DBG] ")
        || trimmed.starts_with("[BTN] ")
        || trimmed.starts_with("[TX] ")
        || trimmed.starts_with("[RESULT] DELIVERED:")
        || trimmed.starts_with("[RESULT] FAILED:")
        || trimmed.starts_with("[ACK] matching ACK received:")
        || trimmed.starts_with("[ACK] timeout on attempt ")
}

/// Checks whether a serial line proves the connected port is RESCUE-LINK Device B.
/// Returns `Some((identity, should_forward_line))` where `should_forward_line` is true
/// when the triggering line itself carries live telemetry (`EVENT|...`, `HB|...`, or ready status)
/// that must still be delivered to `DashboardState::handle_serial_line` after connecting.
pub fn infer_device_b_identity(line: &str) -> Option<(DeviceBIdentity, bool)> {
    let trimmed = clean_line(line);
    if trimmed.is_empty() || is_device_a_signature(trimmed) {
        return None;
    }

    match parse_serial_line(trimmed) {
        ParsedLine::DeviceBHello(identity) => Some((identity, false)),
        ParsedLine::Request(ref req) if req.implies_receiver_ready => Some((
            DeviceBIdentity {
                protocol_version: "1".to_string(),
                firmware_version: None,
            },
            true,
        )),
        ParsedLine::DeviceBHeartbeat { .. } => Some((
            DeviceBIdentity {
                protocol_version: "1".to_string(),
                firmware_version: None,
            },
            true,
        )),
        ParsedLine::ReceiverReady(_)
            if trimmed == "[RADIO] SX1278 initialised OK, listening for requests"
                || trimmed == "[RADIO] recovered, listening" =>
        {
            Some((
                DeviceBIdentity {
                    protocol_version: "1".to_string(),
                    firmware_version: None,
                },
                true,
            ))
        }
        _ => {
            // Device B human-readable request log right before `EVENT|...`
            if trimmed.starts_with("[REQ] SOS from ") || trimmed.starts_with("[REQ] MEDICAL from ")
            {
                Some((
                    DeviceBIdentity {
                        protocol_version: "1".to_string(),
                        firmware_version: None,
                    },
                    false,
                ))
            } else {
                None
            }
        }
    }
}

/// Parses a single newline-stripped USB serial line received from Device B.
pub fn parse_serial_line(line: &str) -> ParsedLine {
    let trimmed = clean_line(line);
    if trimmed.is_empty() {
        return ParsedLine::Ignored;
    }

    // 1. Device B identity handshake or real Device B firmware boot banner
    if trimmed == "HELLO" || trimmed.starts_with("HELLO|") {
        return parse_hello_line(trimmed);
    }
    if trimmed.contains("=== RESCUE-LINK Device B") {
        return ParsedLine::DeviceBHello(DeviceBIdentity {
            protocol_version: "1".to_string(),
            firmware_version: None,
        });
    }

    // Device B prints `Firmware 0.1.0` (Device A prints `Firmware 0.1.0 | device id NODE01`)
    if let Some(rest) = trimmed.strip_prefix("Firmware ") {
        let fw = rest.trim();
        if !fw.contains('|') && is_valid_version_token(fw) {
            return ParsedLine::DeviceBFirmware(fw.to_string());
        }
    }

    // 2. Real Device B machine-readable event line:
    //    EVENT|<device>|<request id>|<SOS|MEDICAL>|<rssi dBm>|<snr dB>|<dup 0/1>|<ack_sent 0/1>
    if trimmed == "EVENT" || trimmed.starts_with("EVENT|") {
        return parse_event_line(trimmed);
    }

    // 3. Real Device B machine-readable heartbeat line:
    //    HB|<uptime s>|<unique requests>
    if trimmed == "HB" || trimmed.starts_with("HB|") {
        return parse_hb_line(trimmed);
    }

    // 4. Legacy / extended receiver heartbeat
    if trimmed == "HEARTBEAT|DEVICE_B" {
        return ParsedLine::ReceiverHeartbeat(None);
    }
    if let Some(rest) = trimmed.strip_prefix("HEARTBEAT|DEVICE_B|") {
        let info = rest.trim();
        return ParsedLine::ReceiverHeartbeat(if info.is_empty() {
            None
        } else {
            Some(info.to_string())
        });
    }

    // 5. Real Device B radio readiness / status log lines
    if trimmed == "[RADIO] SX1278 initialised OK, listening for requests" {
        return ParsedLine::ReceiverReady(Some("SX1278 listening".to_string()));
    }
    if trimmed == "[RADIO] recovered, listening" {
        return ParsedLine::ReceiverReady(Some("SX1278 recovered".to_string()));
    }
    if let Some(rest) = trimmed.strip_prefix("[RADIO] freq ") {
        let detail = rest.trim();
        if !detail.is_empty() {
            return ParsedLine::ReceiverStatus(detail.to_string());
        }
    }
    if let Some(rest) = trimmed.strip_prefix("[RADIO] ") {
        if rest.starts_with("too many errors") || rest.starts_with("recovery failed") {
            return ParsedLine::ReceiverStatus(rest.trim().to_string());
        }
    }
    if let Some(rest) = trimmed.strip_prefix("[FATAL] ") {
        let detail = rest.trim();
        if !detail.is_empty() {
            return ParsedLine::ReceiverStatus(format!("FATAL: {detail}"));
        }
    }

    // 6. Receiver readiness / status lines (protocol spec format)
    if trimmed == "READY" {
        return ParsedLine::ReceiverReady(None);
    }
    if let Some(rest) = trimmed.strip_prefix("READY|") {
        let detail = rest.trim();
        return ParsedLine::ReceiverReady(if detail.is_empty() {
            None
        } else {
            Some(detail.to_string())
        });
    }

    if let Some(rest) = trimmed.strip_prefix("STATUS|") {
        let rest = rest.trim();
        // Support both `STATUS|DEVICE_B|READY[|detail]` and `STATUS|READY[|detail]`
        let normalized = rest.strip_prefix("DEVICE_B|").unwrap_or(rest).trim();
        if normalized == "READY" {
            return ParsedLine::ReceiverReady(None);
        }
        if let Some(detail) = normalized.strip_prefix("READY|") {
            let detail = detail.trim();
            return ParsedLine::ReceiverReady(if detail.is_empty() {
                None
            } else {
                Some(detail.to_string())
            });
        }
        if !normalized.is_empty() {
            return ParsedLine::ReceiverStatus(normalized.to_string());
        }
        return ParsedLine::Ignored;
    }

    // 7. Genuine radio ACK report from Device B
    if trimmed == "ACK_SENT" || trimmed.starts_with("ACK_SENT|") {
        return parse_ack_status_line(trimmed);
    }

    // 8. Forwarded LoRa emergency request (protocol spec format)
    if trimmed == "REQ" || trimmed.starts_with("REQ|") {
        return parse_request_line(trimmed);
    }

    ParsedLine::Ignored
}

fn parse_event_line(trimmed: &str) -> ParsedLine {
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() != 8 {
        return ParsedLine::Malformed(format!("Unexpected EVENT field count in '{trimmed}'"));
    }

    let device_id = parts[1].trim();
    let request_id = parts[2].trim();
    let kind_str = parts[3].trim();
    let rssi_str = parts[4].trim();
    let snr_str = parts[5].trim();
    let dup_str = parts[6].trim();
    let ack_str = parts[7].trim();

    if !is_valid_device_id(device_id) {
        return ParsedLine::Malformed(format!("Invalid device ID in '{trimmed}'"));
    }
    if !is_valid_request_id(request_id) {
        return ParsedLine::Malformed(format!("Invalid request ID in '{trimmed}'"));
    }
    let Some(emergency_type) = EmergencyType::parse(kind_str) else {
        return ParsedLine::Malformed(format!("Unknown emergency type in '{trimmed}'"));
    };

    let rssi = match rssi_str.parse::<i32>() {
        Ok(value) if (-200..=30).contains(&value) => Some(value),
        _ => return ParsedLine::Malformed(format!("Invalid RSSI value in '{trimmed}'")),
    };

    let snr_tenths = match snr_str.parse::<f32>() {
        Ok(value) if value.is_finite() && (-50.0..=50.0).contains(&value) => {
            Some((value * 10.0).round() as i16)
        }
        _ => return ParsedLine::Malformed(format!("Invalid SNR value in '{trimmed}'")),
    };

    let duplicate = match dup_str {
        "0" => false,
        "1" => true,
        _ => return ParsedLine::Malformed(format!("Invalid dup flag in '{trimmed}'")),
    };

    let radio_ack = match ack_str {
        "1" => RadioAckStatus::ReportedSent,
        "0" => RadioAckStatus::ReportedFailed,
        _ => return ParsedLine::Malformed(format!("Invalid ack_sent flag in '{trimmed}'")),
    };

    ParsedLine::Request(IncomingRequest {
        device_id: device_id.to_string(),
        request_id: request_id.to_string(),
        emergency_type,
        rssi,
        snr_tenths,
        duplicate,
        radio_ack,
        implies_receiver_ready: true,
    })
}

fn parse_hb_line(trimmed: &str) -> ParsedLine {
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() != 3 {
        return ParsedLine::Malformed(format!("Unexpected HB field count in '{trimmed}'"));
    }
    let Ok(uptime_secs) = parts[1].trim().parse::<u64>() else {
        return ParsedLine::Malformed(format!("Invalid HB uptime in '{trimmed}'"));
    };
    let Ok(unique_requests) = parts[2].trim().parse::<u32>() else {
        return ParsedLine::Malformed(format!("Invalid HB request count in '{trimmed}'"));
    };
    ParsedLine::DeviceBHeartbeat {
        uptime_secs,
        unique_requests,
    }
}

fn parse_hello_line(trimmed: &str) -> ParsedLine {
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() != 4 && parts.len() != 5 {
        return ParsedLine::Malformed(format!("Invalid HELLO handshake format: '{trimmed}'"));
    }
    if parts[1] != "RESCUE_LINK" || parts[2] != "DEVICE_B" {
        return ParsedLine::Malformed(format!("Unexpected device identity in '{trimmed}'"));
    }
    let proto = parts[3].trim();
    if !is_valid_version_token(proto) {
        return ParsedLine::Malformed(format!("Invalid protocol version in '{trimmed}'"));
    }
    let firmware_version = if parts.len() == 5 {
        let fw = parts[4].trim();
        if fw.is_empty() {
            None
        } else if is_valid_version_token(fw) {
            Some(fw.to_string())
        } else {
            return ParsedLine::Malformed(format!("Invalid firmware version in '{trimmed}'"));
        }
    } else {
        None
    };

    ParsedLine::DeviceBHello(DeviceBIdentity {
        protocol_version: proto.to_string(),
        firmware_version,
    })
}

fn parse_ack_status_line(trimmed: &str) -> ParsedLine {
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() < 3 || parts.len() > 5 {
        return ParsedLine::Malformed(format!("Invalid ACK_SENT field count in '{trimmed}'"));
    }
    let device_id = parts[1].trim();
    let request_id = parts[2].trim();
    if !is_valid_device_id(device_id) || !is_valid_request_id(request_id) {
        return ParsedLine::Malformed(format!("Invalid IDs in '{trimmed}'"));
    }
    let (sent_ok, detail) = if parts.len() == 3 {
        (true, None)
    } else {
        let status = parts[3].trim();
        let ok = match status {
            "OK" | "SENT" => true,
            "FAILED" | "ERR" => false,
            _ => {
                return ParsedLine::Malformed(format!(
                    "Invalid ACK_SENT status '{status}' in '{trimmed}'"
                ));
            }
        };
        let extra = parts
            .get(4)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        (ok, extra)
    };

    ParsedLine::RadioAck(IncomingAckStatus {
        device_id: device_id.to_string(),
        request_id: request_id.to_string(),
        sent_ok,
        detail,
    })
}

fn parse_request_line(trimmed: &str) -> ParsedLine {
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() != 4 && parts.len() != 5 {
        return ParsedLine::Malformed(format!("Unexpected field count in '{trimmed}'"));
    }

    let device_id = parts[1];
    let request_id = parts[2];
    let kind_str = parts[3];

    if !is_valid_device_id(device_id) {
        return ParsedLine::Malformed(format!("Invalid device ID in '{trimmed}'"));
    }

    if !is_valid_request_id(request_id) {
        return ParsedLine::Malformed(format!("Invalid request ID in '{trimmed}'"));
    }

    let Some(emergency_type) = EmergencyType::parse(kind_str) else {
        return ParsedLine::Malformed(format!("Unknown emergency type in '{trimmed}'"));
    };

    let rssi = if parts.len() == 5 {
        if parts[4].is_empty() {
            return ParsedLine::Malformed(format!("Empty RSSI field in '{trimmed}'"));
        }
        match parts[4].parse::<i32>() {
            Ok(value) if (-200..=30).contains(&value) => Some(value),
            _ => return ParsedLine::Malformed(format!("Invalid RSSI value in '{trimmed}'")),
        }
    } else {
        None
    };

    ParsedLine::Request(IncomingRequest {
        device_id: device_id.to_string(),
        request_id: request_id.to_string(),
        emergency_type,
        rssi,
        snr_tenths: None,
        duplicate: false,
        radio_ack: RadioAckStatus::NotReported,
        implies_receiver_ready: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_device_a_sos_without_rssi() {
        let parsed = parse_serial_line("REQ|NODE01|9F3A12C4-0007|SOS\r\n");
        assert_eq!(
            parsed,
            ParsedLine::Request(IncomingRequest {
                device_id: "NODE01".to_string(),
                request_id: "9F3A12C4-0007".to_string(),
                emergency_type: EmergencyType::Sos,
                rssi: None,
                snr_tenths: None,
                duplicate: false,
                radio_ack: RadioAckStatus::NotReported,
                implies_receiver_ready: false,
            })
        );
    }

    #[test]
    fn parses_medical_with_rssi() {
        let parsed = parse_serial_line("REQ|NODE01|a82f-1|MEDICAL|-65\n");
        assert_eq!(
            parsed,
            ParsedLine::Request(IncomingRequest {
                device_id: "NODE01".to_string(),
                request_id: "a82f-1".to_string(),
                emergency_type: EmergencyType::Medical,
                rssi: Some(-65),
                snr_tenths: None,
                duplicate: false,
                radio_ack: RadioAckStatus::NotReported,
                implies_receiver_ready: false,
            })
        );
    }

    #[test]
    fn parses_real_device_b_event_hb_and_boot_lines() {
        assert_eq!(
            parse_serial_line("=== RESCUE-LINK Device B (rescue station) ==="),
            ParsedLine::DeviceBHello(DeviceBIdentity {
                protocol_version: "1".to_string(),
                firmware_version: None,
            })
        );
        assert_eq!(
            parse_serial_line("Firmware 0.1.0"),
            ParsedLine::DeviceBFirmware("0.1.0".to_string())
        );
        assert_eq!(
            parse_serial_line("[RADIO] SX1278 initialised OK, listening for requests"),
            ParsedLine::ReceiverReady(Some("SX1278 listening".to_string()))
        );
        assert_eq!(
            parse_serial_line("EVENT|NODE01|9F3A12C4-0007|SOS|-62|9.5|0|1"),
            ParsedLine::Request(IncomingRequest {
                device_id: "NODE01".to_string(),
                request_id: "9F3A12C4-0007".to_string(),
                emergency_type: EmergencyType::Sos,
                rssi: Some(-62),
                snr_tenths: Some(95),
                duplicate: false,
                radio_ack: RadioAckStatus::ReportedSent,
                implies_receiver_ready: true,
            })
        );
        assert_eq!(
            parse_serial_line("EVENT|NODE01|9F3A12C4-0008|MEDICAL|-78|-2.5|1|0"),
            ParsedLine::Request(IncomingRequest {
                device_id: "NODE01".to_string(),
                request_id: "9F3A12C4-0008".to_string(),
                emergency_type: EmergencyType::Medical,
                rssi: Some(-78),
                snr_tenths: Some(-25),
                duplicate: true,
                radio_ack: RadioAckStatus::ReportedFailed,
                implies_receiver_ready: true,
            })
        );
        assert_eq!(
            parse_serial_line("HB|30|2"),
            ParsedLine::DeviceBHeartbeat {
                uptime_secs: 30,
                unique_requests: 2,
            }
        );
        assert!(matches!(
            parse_serial_line("EVENT|NODE01|bad"),
            ParsedLine::Malformed(_)
        ));
        assert!(matches!(
            parse_serial_line("HB|notanumber|0"),
            ParsedLine::Malformed(_)
        ));
    }

    #[test]
    fn distinguishes_device_a_from_device_b_signatures() {
        assert!(is_device_a_signature(
            "=== RESCUE-LINK Device A (emergency transmitter) ==="
        ));
        assert!(is_device_a_signature("Firmware 0.1.0 | device id NODE01"));
        assert!(is_device_a_signature(
            "[RADIO] SX1278 initialised OK, listening"
        ));
        assert!(is_device_a_signature(
            "[SYS] session 9F3A12C4 | SOS=GPIO32 MEDICAL=GPIO33"
        ));
        assert!(is_device_a_signature(
            "[BTN] SOS pressed -> request 9F3A12C4-0001"
        ));
        assert!(infer_device_b_identity(
            "=== RESCUE-LINK Device A (emergency transmitter) ==="
        )
        .is_none());

        assert!(!is_device_a_signature(
            "=== RESCUE-LINK Device B (rescue station) ==="
        ));
        assert!(!is_device_a_signature(
            "[RADIO] SX1278 initialised OK, listening for requests"
        ));
        assert!(infer_device_b_identity(
            "=== RESCUE-LINK Device B (rescue station) ==="
        )
        .is_some());
        let (_, forward_event) =
            infer_device_b_identity("EVENT|NODE01|9F3A12C4-0007|SOS|-62|9.5|0|1").unwrap();
        assert!(forward_event);
        let (_, forward_hb) = infer_device_b_identity("HB|30|0").unwrap();
        assert!(forward_hb);
    }

    #[test]
    fn parses_device_b_handshake_and_heartbeat() {
        assert_eq!(
            parse_serial_line("HELLO|RESCUE_LINK|DEVICE_B|1"),
            ParsedLine::DeviceBHello(DeviceBIdentity {
                protocol_version: "1".to_string(),
                firmware_version: None,
            })
        );
        assert_eq!(
            parse_serial_line("HELLO|RESCUE_LINK|DEVICE_B|1|0.2.0"),
            ParsedLine::DeviceBHello(DeviceBIdentity {
                protocol_version: "1".to_string(),
                firmware_version: Some("0.2.0".to_string()),
            })
        );
        assert!(matches!(
            parse_serial_line("HELLO|OTHER_APP|DEVICE_B|1"),
            ParsedLine::Malformed(_)
        ));
        assert_eq!(
            parse_serial_line("HEARTBEAT|DEVICE_B|uptime=42s"),
            ParsedLine::ReceiverHeartbeat(Some("uptime=42s".to_string()))
        );
    }

    #[test]
    fn parses_ready_status_and_radio_ack_lines() {
        assert_eq!(parse_serial_line("READY"), ParsedLine::ReceiverReady(None));
        assert_eq!(
            parse_serial_line("STATUS|DEVICE_B|READY"),
            ParsedLine::ReceiverReady(None)
        );
        assert_eq!(
            parse_serial_line("STATUS|DEVICE_B|READY|SX1278 433MHz"),
            ParsedLine::ReceiverReady(Some("SX1278 433MHz".to_string()))
        );
        assert_eq!(
            parse_serial_line("STATUS|READY|SX1278 433MHz"),
            ParsedLine::ReceiverReady(Some("SX1278 433MHz".to_string()))
        );
        assert_eq!(
            parse_serial_line("STATUS|LISTENING"),
            ParsedLine::ReceiverStatus("LISTENING".to_string())
        );
        assert_eq!(
            parse_serial_line("ACK_SENT|NODE01|9F3A12C4-0001|OK"),
            ParsedLine::RadioAck(IncomingAckStatus {
                device_id: "NODE01".to_string(),
                request_id: "9F3A12C4-0001".to_string(),
                sent_ok: true,
                detail: None,
            })
        );
        assert_eq!(
            parse_serial_line("ACK_SENT|NODE01|9F3A12C4-0001|FAILED|TX_TIMEOUT"),
            ParsedLine::RadioAck(IncomingAckStatus {
                device_id: "NODE01".to_string(),
                request_id: "9F3A12C4-0001".to_string(),
                sent_ok: false,
                detail: Some("TX_TIMEOUT".to_string()),
            })
        );
    }

    #[test]
    fn rejects_malformed_requests() {
        let bad_lines = [
            "REQ",
            "REQ|NODE01|a82f-1",
            "REQ|NODE01|a82f-1|SOS|-65|EXTRA",
            "REQ||a82f-1|SOS",
            "REQ|BAD-NODE!|a82f-1|SOS",
            "REQ|NODE01||SOS",
            "REQ|NODE01|a82f-1|FIRE",
            "REQ|NODE01|a82f-1|SOS|notanumber",
            "REQ|NODE01|a82f-1|SOS|-999",
            "REQ|NODE01|a82f-1|SOS|",
        ];

        for line in bad_lines {
            assert!(
                matches!(parse_serial_line(line), ParsedLine::Malformed(_)),
                "Expected malformed for: {line}"
            );
        }
    }

    #[test]
    fn ignores_non_protocol_lines() {
        assert_eq!(parse_serial_line(""), ParsedLine::Ignored);
        assert_eq!(parse_serial_line("   "), ParsedLine::Ignored);
        assert_eq!(
            parse_serial_line("[RADIO] SX1278 initialised OK, listening"),
            ParsedLine::Ignored
        );
        assert_eq!(
            parse_serial_line("ACK|NODE01|9F3A12C4-0007"),
            ParsedLine::Ignored
        );
    }
}
