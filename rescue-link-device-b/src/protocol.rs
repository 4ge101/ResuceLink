//! RESCUE-LINK packet format (plain ASCII, fields separated by '|').
//!
//!   Request (A -> B):  REQ|<DEVICE_ID>|<REQUEST_ID>|<TYPE>
//!   Ack     (B -> A):  ACK|<DEVICE_ID>|<REQUEST_ID>
//!
//!   DEVICE_ID  : 1..16 chars of [A-Za-z0-9_]            e.g. NODE01
//!   REQUEST_ID : <SESSION>-<SEQ>
//!                SESSION = 8 uppercase hex digits, random per boot
//!                SEQ     = decimal, starts at 0001, increments per event
//!                                                        e.g. 9F3A12C4-0007
//!   TYPE       : SOS | MEDICAL
//!
//!   Examples:
//!     REQ|NODE01|9F3A12C4-0007|SOS
//!     REQ|NODE01|9F3A12C4-0008|MEDICAL
//!     ACK|NODE01|9F3A12C4-0007
//!
//! Rules: no trailing newline or spaces; retries of one event reuse the same
//! REQUEST_ID, so Device B can detect duplicates and should re-ACK each copy.

/// Identifier of this transmitter. Change per device.
pub const DEVICE_ID: &str = "NODE01";

const fn is_valid_token(b: &[u8]) -> bool {
    if b.is_empty() || b.len() > 16 {
        return false;
    }
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if !(c.is_ascii_alphanumeric() || c == b'_') {
            return false;
        }
        i += 1;
    }
    true
}
const _: () = assert!(
    is_valid_token(DEVICE_ID.as_bytes()),
    "DEVICE_ID must be 1..16 chars of A-Z a-z 0-9 _"
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EmergencyKind {
    Sos,
    Medical,
}

impl EmergencyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EmergencyKind::Sos => "SOS",
            EmergencyKind::Medical => "MEDICAL",
        }
    }
}

/// Generates "<SESSION>-<SEQ>" request IDs.
pub struct RequestIdGenerator {
    session: u32,
    seq: u32,
}

impl RequestIdGenerator {
    pub fn new(session: u32) -> Self {
        Self { session, seq: 0 }
    }

    pub fn session_hex(&self) -> String {
        format!("{:08X}", self.session)
    }

    pub fn next_id(&mut self) -> String {
        self.seq = self.seq.wrapping_add(1);
        format!("{:08X}-{:04}", self.session, self.seq)
    }
}

pub fn encode_request(request_id: &str, kind: EmergencyKind) -> String {
    format!("REQ|{}|{}|{}", DEVICE_ID, request_id, kind.as_str())
}

/// True only for exactly `ACK|<our DEVICE_ID>|<expected_id>` (no extra fields).
pub fn is_ack_for(payload: &[u8], expected_id: &str) -> bool {
    let Ok(text) = core::str::from_utf8(payload) else {
        return false;
    };
    let mut it = text.split('|');
    matches!(
        (it.next(), it.next(), it.next(), it.next()),
        (Some("ACK"), Some(dev), Some(id), None) if dev == DEVICE_ID && id == expected_id
    )
}

// ---- Helpers intended for Device B (kept here so both sides share one spec) ----

/// Parses a request into (device_id, request_id, kind).
#[allow(dead_code)]
pub fn parse_request(payload: &[u8]) -> Option<(&str, &str, EmergencyKind)> {
    let text = core::str::from_utf8(payload).ok()?;
    let mut it = text.split('|');
    let (tag, dev, id, kind, extra) = (it.next()?, it.next()?, it.next()?, it.next()?, it.next());
    if tag != "REQ" || extra.is_some() || !is_valid_token(dev.as_bytes()) || id.is_empty() {
        return None;
    }
    let kind = match kind {
        "SOS" => EmergencyKind::Sos,
        "MEDICAL" => EmergencyKind::Medical,
        _ => return None,
    };
    Some((dev, id, kind))
}

#[allow(dead_code)]
pub fn encode_ack(device_id: &str, request_id: &str) -> String {
    format!("ACK|{}|{}", device_id, request_id)
}
