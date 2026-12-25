use chrono::Local;

use crate::protocol::{DeviceBIdentity, EmergencyRequest, EmergencyType, RadioAckStatus};

/// Which physical device panel is highlighted when inspecting the Devices Overview.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DeviceFocus {
    #[default]
    Both,
    DeviceA,
    DeviceB,
}

/// Real, verified connection lifecycle of Device B (the USB-connected LoRa receiver).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DeviceBConnectionState {
    Searching,
    Detected {
        port: String,
    },
    Verifying {
        port: String,
    },
    Connecting {
        port: String,
    },
    /// Identity verified via `HELLO|RESCUE_LINK|DEVICE_B|...`, waiting for radio readiness.
    Connected {
        port: String,
        baud_rate: u32,
    },
    /// Identity verified AND Device B explicitly reported radio initialization (`STATUS|DEVICE_B|READY`).
    Ready {
        port: String,
        baud_rate: u32,
        detail: Option<String>,
    },
    Disconnected,
    Error(String),
}

impl DeviceBConnectionState {
    /// True ONLY when Device B's identity has been verified via handshake.
    pub fn is_verified_connected(&self) -> bool {
        matches!(
            self,
            DeviceBConnectionState::Connected { .. } | DeviceBConnectionState::Ready { .. }
        )
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, DeviceBConnectionState::Ready { .. })
    }

    pub fn is_busy_or_connected(&self) -> bool {
        matches!(
            self,
            DeviceBConnectionState::Detected { .. }
                | DeviceBConnectionState::Verifying { .. }
                | DeviceBConnectionState::Connecting { .. }
                | DeviceBConnectionState::Connected { .. }
                | DeviceBConnectionState::Ready { .. }
        )
    }

    pub fn port_name(&self) -> Option<&str> {
        match self {
            DeviceBConnectionState::Detected { port }
            | DeviceBConnectionState::Verifying { port }
            | DeviceBConnectionState::Connecting { port }
            | DeviceBConnectionState::Connected { port, .. }
            | DeviceBConnectionState::Ready { port, .. } => Some(port.as_str()),
            _ => None,
        }
    }

    /// Plain-language status label for operators.
    pub fn short_label(&self) -> &'static str {
        match self {
            DeviceBConnectionState::Searching => "Searching for receiver",
            DeviceBConnectionState::Detected { .. } => "Receiver detected",
            DeviceBConnectionState::Verifying { .. } => "Verifying identity",
            DeviceBConnectionState::Connecting { .. } => "Connecting",
            DeviceBConnectionState::Connected { .. } => "Connected",
            DeviceBConnectionState::Ready { .. } => "Receiver ready",
            DeviceBConnectionState::Disconnected => "Disconnected",
            DeviceBConnectionState::Error(_) => "Connection error",
        }
    }

    pub fn top_bar_label(&self) -> String {
        match self {
            DeviceBConnectionState::Searching => "Searching for Device B...".to_string(),
            DeviceBConnectionState::Detected { port } => format!("USB Detected ({port})"),
            DeviceBConnectionState::Verifying { port } => format!("Verifying Device B ({port})..."),
            DeviceBConnectionState::Connecting { port } => format!("Connecting ({port})..."),
            DeviceBConnectionState::Connected { port, .. } => format!("Device B Connected ({port})"),
            DeviceBConnectionState::Ready { port, .. } => format!("Device B Ready ({port})"),
            DeviceBConnectionState::Disconnected => "Receiver Disconnected".to_string(),
            DeviceBConnectionState::Error(_) => "Receiver Connection Error".to_string(),
        }
    }
}

/// Complete real-time telemetry state for Device B (Rescue Receiver).
#[derive(Clone, Debug)]
pub struct DeviceBState {
    pub connection: DeviceBConnectionState,
    pub auto_discover: bool,
    pub identity_verified: bool,
    pub protocol_version: Option<String>,
    pub firmware_version: Option<String>,
    pub readiness_text: Option<String>,
    pub last_heartbeat: Option<String>,
    pub last_lora_packet: Option<String>,
    pub last_lora_timestamp: Option<String>,
    pub last_probe_note: Option<String>,
}

impl Default for DeviceBState {
    fn default() -> Self {
        Self {
            connection: DeviceBConnectionState::Searching,
            auto_discover: true,
            identity_verified: false,
            protocol_version: None,
            firmware_version: None,
            readiness_text: None,
            last_heartbeat: None,
            last_lora_packet: None,
            last_lora_timestamp: None,
            last_probe_note: None,
        }
    }
}

impl DeviceBState {
    pub fn mark_verified_connected(
        &mut self,
        port: String,
        baud_rate: u32,
        identity: DeviceBIdentity,
    ) {
        self.identity_verified = true;
        self.protocol_version = Some(identity.protocol_version);
        self.firmware_version = identity.firmware_version;
        self.readiness_text = None;
        self.last_probe_note = None;
        self.connection = DeviceBConnectionState::Connected { port, baud_rate };
    }

    pub fn mark_ready(&mut self, detail: Option<String>) {
        self.readiness_text = Some(match &detail {
            Some(info) => format!("Initialized ({info})"),
            None => "Initialized & Listening".to_string(),
        });
        if let DeviceBConnectionState::Connected { port, baud_rate }
        | DeviceBConnectionState::Ready {
            port, baud_rate, ..
        } = &self.connection
        {
            self.connection = DeviceBConnectionState::Ready {
                port: port.clone(),
                baud_rate: *baud_rate,
                detail,
            };
        }
    }

    pub fn mark_status(&mut self, status: String) {
        self.readiness_text = Some(status);
    }

    pub fn record_heartbeat(&mut self, info: Option<String>) {
        let now = Local::now().format("%H:%M:%S").to_string();
        self.last_heartbeat = Some(match info {
            Some(extra) => format!("{now} ({extra})"),
            None => now,
        });
    }

    pub fn record_lora_packet(&mut self, req: &EmergencyRequest) {
        self.last_lora_packet = Some(format!(
            "{} {} ({})",
            req.emergency_type.as_str(),
            req.device_id,
            req.request_id
        ));
        self.last_lora_timestamp = Some(req.timestamp.clone());
    }

    pub fn clear_connection_session(&mut self, next_state: DeviceBConnectionState) {
        self.connection = next_state;
        self.identity_verified = false;
        self.protocol_version = None;
        self.firmware_version = None;
        self.readiness_text = None;
        self.last_heartbeat = None;
    }
}

/// Honest connectivity status for a Device A LoRa field sender.
/// Device A does not emit periodic heartbeats, so we NEVER claim "Online" or "Powered off".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeviceASenderStatus {
    /// No LoRa request has been received from any sender yet.
    NotDetectedYet,
    /// A genuine LoRa request was received from this sender during this session.
    MessageReceived,
    /// Sender exists in saved local history from an earlier session, not yet heard in this session.
    PreviouslyDetected,
}

impl DeviceASenderStatus {
    pub fn label(self) -> &'static str {
        match self {
            DeviceASenderStatus::NotDetectedYet => "Not detected yet",
            DeviceASenderStatus::MessageReceived => "Message received",
            DeviceASenderStatus::PreviouslyDetected => "Previously detected",
        }
    }
}

/// Real observed information for a single Device A field sender identified by its packet `device_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceASenderRecord {
    pub device_id: String,
    pub last_request_id: String,
    pub last_emergency_type: EmergencyType,
    pub last_heard: String,
    pub last_rssi: Option<i32>,
    pub last_snr_tenths: Option<i16>,
    pub last_ack_status: RadioAckStatus,
    pub last_ack_request_id: Option<String>,
    pub total_requests: usize,
    pub heard_this_session: bool,
}

impl DeviceASenderRecord {
    pub fn status(&self) -> DeviceASenderStatus {
        if self.heard_this_session {
            DeviceASenderStatus::MessageReceived
        } else {
            DeviceASenderStatus::PreviouslyDetected
        }
    }

    pub fn ack_summary(&self) -> String {
        match (&self.last_ack_status, &self.last_ack_request_id) {
            (RadioAckStatus::ReportedSent, Some(req_id)) => format!("Radio ACK sent ({req_id})"),
            (RadioAckStatus::ReportedSent, None) => "Radio ACK sent".to_string(),
            (RadioAckStatus::ReportedFailed, Some(req_id)) => {
                format!("Radio ACK failed ({req_id})")
            }
            (RadioAckStatus::ReportedFailed, None) => "Radio ACK failed".to_string(),
            (RadioAckStatus::NotReported, _) => "Communication info unavailable".to_string(),
        }
    }
}

/// Registry of all real Device A senders discovered from actual LoRa packets (never invented).
#[derive(Clone, Debug, Default)]
pub struct DeviceRegistry {
    /// Senders ordered with the most recently heard sender first.
    pub senders: Vec<DeviceASenderRecord>,
    pub selected_sender_id: Option<String>,
}

impl DeviceRegistry {
    /// Seeds previously detected senders from historical CSV logs.
    /// Marks `heard_this_session = false` so they honestly appear as "Previously detected".
    pub fn load_from_history(&mut self, requests: &[EmergencyRequest]) {
        self.senders.clear();
        for req in requests {
            self.upsert_request(req, false);
        }
        if self.selected_sender_id.is_none() {
            self.selected_sender_id = self.senders.first().map(|s| s.device_id.clone());
        }
    }

    /// Records a newly arrived live LoRa emergency request from a Device A sender.
    pub fn record_live_request(&mut self, req: &EmergencyRequest) {
        self.upsert_request(req, true);
        self.selected_sender_id = Some(req.device_id.clone());
    }

    /// Records a genuine radio ACK outcome reported by Device B for a sender/request.
    pub fn record_radio_ack(&mut self, device_id: &str, request_id: &str, sent_ok: bool) {
        if let Some(sender) = self.senders.iter_mut().find(|s| s.device_id == device_id) {
            sender.last_ack_status = if sent_ok {
                RadioAckStatus::ReportedSent
            } else {
                RadioAckStatus::ReportedFailed
            };
            sender.last_ack_request_id = Some(request_id.to_string());
        }
    }

    /// Returns the currently selected sender, or the most recently heard sender.
    pub fn active_sender(&self) -> Option<&DeviceASenderRecord> {
        if let Some(sel) = self.selected_sender_id.as_deref() {
            if let Some(found) = self.senders.iter().find(|s| s.device_id == sel) {
                return Some(found);
            }
        }
        self.senders.first()
    }

    pub fn select_sender_by_index(&mut self, idx: usize) {
        if let Some(sender) = self.senders.get(idx) {
            self.selected_sender_id = Some(sender.device_id.clone());
        }
    }

    fn upsert_request(&mut self, req: &EmergencyRequest, live: bool) {
        if let Some(pos) = self
            .senders
            .iter()
            .position(|s| s.device_id == req.device_id)
        {
            let mut record = self.senders.remove(pos);
            record.last_request_id = req.request_id.clone();
            record.last_emergency_type = req.emergency_type;
            record.last_heard = req.timestamp.clone();
            record.last_rssi = req.rssi;
            record.last_snr_tenths = req.snr_tenths;
            record.total_requests += 1;
            if live {
                record.heard_this_session = true;
            }
            if req.radio_ack != RadioAckStatus::NotReported {
                record.last_ack_status = req.radio_ack;
                record.last_ack_request_id = Some(req.request_id.clone());
            }
            self.senders.insert(0, record);
        } else {
            self.senders.insert(
                0,
                DeviceASenderRecord {
                    device_id: req.device_id.clone(),
                    last_request_id: req.request_id.clone(),
                    last_emergency_type: req.emergency_type,
                    last_heard: req.timestamp.clone(),
                    last_rssi: req.rssi,
                    last_snr_tenths: req.snr_tenths,
                    last_ack_status: req.radio_ack,
                    last_ack_request_id: if req.radio_ack != RadioAckStatus::NotReported {
                        Some(req.request_id.clone())
                    } else {
                        None
                    },
                    total_requests: 1,
                    heard_this_session: live,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(dev: &str, id: &str, kind: EmergencyType, rssi: Option<i32>) -> EmergencyRequest {
        EmergencyRequest {
            timestamp: "2026-12-15 16:00:00".to_string(),
            device_id: dev.to_string(),
            request_id: id.to_string(),
            emergency_type: kind,
            rssi,
            snr_tenths: None,
            radio_ack: RadioAckStatus::NotReported,
            reviewed: false,
        }
    }

    #[test]
    fn distinguishes_history_from_live_and_tracks_multiple_senders() {
        let mut reg = DeviceRegistry::default();
        reg.load_from_history(&[req("NODE01", "AAAA0001-0001", EmergencyType::Sos, Some(-70))]);

        assert_eq!(reg.senders.len(), 1);
        assert_eq!(reg.senders[0].status(), DeviceASenderStatus::PreviouslyDetected);

        reg.record_live_request(&req("NODE02", "BBBB0002-0001", EmergencyType::Medical, Some(-62)));
        assert_eq!(reg.senders.len(), 2);
        assert_eq!(reg.senders[0].device_id, "NODE02");
        assert_eq!(reg.senders[0].status(), DeviceASenderStatus::MessageReceived);
        assert_eq!(reg.senders[1].device_id, "NODE01");
        assert_eq!(reg.senders[1].status(), DeviceASenderStatus::PreviouslyDetected);

        reg.record_radio_ack("NODE02", "BBBB0002-0001", true);
        assert_eq!(reg.senders[0].last_ack_status, RadioAckStatus::ReportedSent);
    }

    #[test]
    fn device_b_state_requires_verification_for_connected() {
        let mut dev_b = DeviceBState::default();
        assert!(!dev_b.connection.is_verified_connected());
        dev_b.connection = DeviceBConnectionState::Verifying {
            port: "/dev/ttyUSB0".to_string(),
        };
        assert!(!dev_b.connection.is_verified_connected());

        dev_b.mark_verified_connected(
            "/dev/ttyUSB0".to_string(),
            115_200,
            DeviceBIdentity {
                protocol_version: "1".to_string(),
                firmware_version: Some("0.1.0".to_string()),
            },
        );
        assert!(dev_b.connection.is_verified_connected());
        assert!(!dev_b.connection.is_ready());

        dev_b.mark_ready(Some("SX1278 433MHz".to_string()));
        assert!(dev_b.connection.is_ready());
    }
}
