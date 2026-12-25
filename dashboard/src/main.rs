mod devices;
mod manual;
mod protocol;
mod scene;
mod serial;
mod storage;
mod ui_3d;
mod ui_overlay;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::ButtonState;
use bevy::light::DirectionalLightShadowMap;
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings};
use bevy::prelude::*;
use bevy::render::settings::{PowerPreference, RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::window::{PresentMode, PrimaryWindow, WindowResolution};

use crate::devices::{DeviceBConnectionState, DeviceBState, DeviceFocus, DeviceRegistry};
use crate::manual::{clamp_manual_location, next_location, prev_location, ONBOARDING_STEPS};
use crate::protocol::{
    parse_serial_line, EmergencyRequest, EmergencyType, ParsedLine, RadioAckStatus,
};
use crate::scene::{
    animate_station_systems, apply_graphics_quality, setup_command_station, CameraPreset,
    CameraRig, GraphicsQuality, GraphicsSettings, HardwareUnit, MainCamera3d, ManualBookTarget,
    PhysicalButton, PickTarget, ScreenId, ScreenSurface,
};
use crate::serial::{list_ports, PortInfo, SerialEvent, SerialManager, DEFAULT_BAUD_RATE};
use crate::storage::{
    append_request, default_log_path, export_csv, load_history, load_operator_prefs,
    prefs_path_for_log, save_operator_prefs, suggested_export_path, OperatorPrefs,
};
use crate::ui_3d::{
    setup_3d_ui_roots, sync_3d_screens, update_screen_animations_and_camera_sleep, ScreenHitbox,
};
use crate::ui_overlay::{handle_overlay_interactions, sync_overlay_ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TypeFilter {
    All,
    Sos,
    Medical,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoticeKind {
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

/// Unified interactive actions triggered by physical 3D buttons, 3D displays, or desk hardware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConsoleAction {
    SetCamera(CameraPreset),
    SetQuality(GraphicsQuality),
    FocusDevice(DeviceFocus),
    SelectSenderIndex(usize),
    ToggleAutoDiscover,
    RefreshPorts,
    SelectPortIndex(usize),
    ToggleConnection,
    SetFilter(TypeFilter),
    ToggleSosFilter,
    ResetFilters,
    FocusSearch,
    ClearSearch,
    SelectRequestByIndex(usize),
    ClearSelection,
    ToggleReviewedByIndex(usize),
    ScrollHistory(i32),
    OpenExport,
    ToggleExportScope,
    ConfirmExport,
    CancelExport,
    DismissNotice,
    OpenManual,
}

#[derive(Resource)]
pub struct DashboardState {
    pub serial: SerialManager,
    pub ports: Vec<PortInfo>,
    pub selected_port: Option<String>,
    pub device_b: DeviceBState,
    pub device_registry: DeviceRegistry,
    pub device_focus: DeviceFocus,

    pub log_path: PathBuf,
    pub prefs_path: PathBuf,
    pub prefs: OperatorPrefs,

    pub requests: Vec<EmergencyRequest>,
    pub seen_request_ids: HashSet<String>,

    pub search_query: String,
    pub search_focused: bool,
    pub type_filter: TypeFilter,
    pub selected_request_id: Option<String>,
    pub malformed_count: usize,

    pub notice: Option<Notice>,
    pub history_scroll: usize,

    pub export_panel_open: bool,
    pub export_filtered_only: bool,
    pub export_path_preview: String,

    // Interactive 3D Manual Book & First-Launch Onboarding state
    pub manual_open: bool,
    pub manual_opening: bool,
    pub book_open_t: f32,
    pub manual_chapter: usize,
    pub manual_page: usize,
    pub manual_search_query: String,
    pub manual_search_focused: bool,
    pub onboarding_open: bool,
    pub onboarding_step: usize,

    pub hovered_screen_action: Option<(ScreenId, ConsoleAction)>,
    pub hovered_physical_action: Option<ConsoleAction>,
    pub hovered_book: bool,

    pub new_request_flash: f32,
    pub rx_blink_timer: f32,

    pub dirty_main: bool,
    pub dirty_devices: bool,
    pub dirty_deck: bool,
    pub dirty_book_cover: bool,
    pub dirty_overlay: bool,
}

impl DashboardState {
    pub fn with_log_path(log_path: PathBuf) -> Self {
        Self::with_log_and_serial(log_path, SerialManager::new())
    }

    pub fn with_log_and_serial(log_path: PathBuf, serial: SerialManager) -> Self {
        let loaded = load_history(&log_path);
        let seen_request_ids: HashSet<String> = loaded
            .requests
            .iter()
            .map(|r| r.request_id.clone())
            .collect();

        let mut device_registry = DeviceRegistry::default();
        device_registry.load_from_history(&loaded.requests);

        let prefs_path = prefs_path_for_log(&log_path);
        let prefs = load_operator_prefs(&prefs_path);
        let (manual_chapter, manual_page) =
            clamp_manual_location(prefs.last_manual_chapter, prefs.last_manual_page);
        let onboarding_open = !prefs.onboarding_completed;

        let notice = loaded.warning.map(|text| Notice {
            kind: NoticeKind::Error,
            text,
        });

        Self {
            serial,
            ports: Vec::new(),
            selected_port: None,
            device_b: DeviceBState::default(),
            device_registry,
            device_focus: DeviceFocus::Both,
            log_path,
            prefs_path,
            prefs,
            requests: loaded.requests,
            seen_request_ids,
            search_query: String::new(),
            search_focused: false,
            type_filter: TypeFilter::All,
            selected_request_id: None,
            malformed_count: 0,
            notice,
            history_scroll: 0,
            export_panel_open: false,
            export_filtered_only: false,
            export_path_preview: String::new(),
            manual_open: false,
            manual_opening: false,
            book_open_t: 0.0,
            manual_chapter,
            manual_page,
            manual_search_query: String::new(),
            manual_search_focused: false,
            onboarding_open,
            onboarding_step: 0,
            hovered_screen_action: None,
            hovered_physical_action: None,
            hovered_book: false,
            new_request_flash: 0.0,
            rx_blink_timer: 0.0,
            dirty_main: true,
            dirty_devices: true,
            dirty_deck: true,
            dirty_book_cover: true,
            dirty_overlay: onboarding_open,
        }
    }

    pub fn is_overlay_active(&self) -> bool {
        self.manual_open || self.onboarding_open
    }

    pub fn mark_screen_dirty(&mut self, id: ScreenId) {
        match id {
            ScreenId::MainMonitor => self.dirty_main = true,
            ScreenId::DevicesPanel => self.dirty_devices = true,
            ScreenId::ControlDeck => self.dirty_deck = true,
            ScreenId::BookCover => self.dirty_book_cover = true,
        }
    }

    pub fn mark_all_screens_dirty(&mut self) {
        self.dirty_main = true;
        self.dirty_devices = true;
        self.dirty_deck = true;
    }

    pub fn any_screen_dirty(&self) -> bool {
        self.dirty_main || self.dirty_devices || self.dirty_deck || self.dirty_book_cover
    }

    pub fn clear_dirty_flags(&mut self) {
        self.dirty_main = false;
        self.dirty_devices = false;
        self.dirty_deck = false;
        self.dirty_book_cover = false;
    }

    pub fn persist_prefs(&self) {
        let _ = save_operator_prefs(&self.prefs_path, &self.prefs);
    }

    pub fn open_manual(&mut self) {
        if self.manual_open || self.manual_opening {
            return;
        }
        self.search_focused = false;
        self.onboarding_open = false;
        self.manual_search_focused = false;
        if self.prefs.reduced_motion {
            self.manual_open = true;
            self.manual_opening = false;
            self.book_open_t = 1.0;
            self.dirty_overlay = true;
        } else {
            self.manual_opening = true;
        }
        self.dirty_deck = true;
    }

    pub fn close_manual(&mut self) {
        if !self.manual_open && !self.manual_opening {
            return;
        }
        self.manual_open = false;
        self.manual_opening = false;
        self.manual_search_focused = false;
        self.dirty_overlay = true;
        self.dirty_deck = true;
    }

    pub fn set_manual_location(&mut self, chapter: usize, page: usize) {
        let (ch, pg) = clamp_manual_location(chapter, page);
        self.manual_chapter = ch;
        self.manual_page = pg;
        self.manual_search_query.clear();
        self.manual_search_focused = false;
        self.prefs.last_manual_chapter = ch;
        self.prefs.last_manual_page = pg;
        self.persist_prefs();
        self.dirty_overlay = true;
    }

    pub fn manual_next_page(&mut self) {
        if let Some((ch, pg)) = next_location(self.manual_chapter, self.manual_page) {
            self.set_manual_location(ch, pg);
        }
    }

    pub fn manual_prev_page(&mut self) {
        if let Some((ch, pg)) = prev_location(self.manual_chapter, self.manual_page) {
            self.set_manual_location(ch, pg);
        }
    }

    pub fn complete_onboarding(&mut self) {
        self.onboarding_open = false;
        self.prefs.onboarding_completed = true;
        self.persist_prefs();
        self.dirty_overlay = true;
    }

    pub fn start_auto_discovery(&mut self) {
        self.device_b.auto_discover = true;
        self.device_b
            .clear_connection_session(DeviceBConnectionState::Searching);
        self.notice = None;
        self.serial.start_auto_discovery();
        self.mark_all_screens_dirty();
    }

    pub fn refresh_ports(&mut self) {
        match list_ports() {
            Ok(ports) => {
                self.update_port_list(ports);
            }
            Err(err) => {
                self.ports.clear();
                self.selected_port = None;
                self.notice = Some(Notice {
                    kind: NoticeKind::Error,
                    text: err,
                });
                self.dirty_main = true;
            }
        }
        self.dirty_devices = true;
    }

    fn update_port_list(&mut self, ports: Vec<PortInfo>) {
        let keep_selected = self
            .selected_port
            .as_ref()
            .is_some_and(|sel| ports.iter().any(|p| &p.name == sel));
        if !keep_selected {
            self.selected_port = ports.first().map(|p| p.name.clone());
        }
        self.ports = ports;
    }

    pub fn connect_selected_port(&mut self) {
        let Some(port_name) = self.selected_port.clone() else {
            self.notice = Some(Notice {
                kind: NoticeKind::Error,
                text: "No USB serial port found. Plug in Device B and click Refresh or enable Auto-Scan."
                    .to_string(),
            });
            self.dirty_main = true;
            return;
        };

        self.notice = None;
        self.device_b.auto_discover = false;
        self.device_b
            .clear_connection_session(DeviceBConnectionState::Connecting {
                port: port_name.clone(),
            });
        self.serial.connect_manual(port_name, DEFAULT_BAUD_RATE);
        self.mark_all_screens_dirty();
    }

    pub fn disconnect_port(&mut self) {
        self.serial.disconnect();
        self.device_b.auto_discover = false;
        self.device_b
            .clear_connection_session(DeviceBConnectionState::Disconnected);
        self.mark_all_screens_dirty();
    }

    /// Applies one background serial/discovery event to dashboard state.
    pub fn apply_serial_event(&mut self, event: SerialEvent) {
        match event {
            SerialEvent::PortsUpdated(ports) => {
                self.update_port_list(ports);
                self.dirty_devices = true;
            }
            SerialEvent::Searching => {
                if !self.device_b.connection.is_verified_connected() {
                    self.device_b
                        .clear_connection_session(DeviceBConnectionState::Searching);
                    self.mark_all_screens_dirty();
                }
            }
            SerialEvent::PortDetected { port } => {
                self.device_b.connection = DeviceBConnectionState::Detected { port };
                self.mark_all_screens_dirty();
            }
            SerialEvent::Verifying { port } => {
                self.device_b.connection = DeviceBConnectionState::Verifying { port };
                self.mark_all_screens_dirty();
            }
            SerialEvent::Connecting { port } => {
                self.device_b.connection = DeviceBConnectionState::Connecting { port };
                self.mark_all_screens_dirty();
            }
            SerialEvent::VerifiedConnected {
                port,
                baud_rate,
                identity,
            } => {
                self.device_b
                    .mark_verified_connected(port, baud_rate, identity);
                self.notice = None;
                self.mark_all_screens_dirty();
            }
            SerialEvent::VerificationRejected { port, reason } => {
                if reason.to_ascii_lowercase().contains("busy") {
                    self.device_b.last_probe_note = Some(reason.clone());
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: reason,
                    });
                    self.dirty_main = true;
                } else if reason.starts_with("Detected Device A") {
                    self.device_b.last_probe_note = Some(format!("{port}: {reason}"));
                } else {
                    self.device_b.last_probe_note =
                        Some(format!("Skipped non-Device-B port {port}: {reason}"));
                }
                self.dirty_devices = true;
            }
            SerialEvent::LineReceived(line) => {
                self.handle_serial_line(&line);
            }
            SerialEvent::Disconnected { reason, will_retry } => {
                let next_state = if will_retry {
                    DeviceBConnectionState::Searching
                } else {
                    DeviceBConnectionState::Disconnected
                };
                self.device_b.clear_connection_session(next_state);
                if let Some(text) = reason {
                    let msg = if will_retry {
                        format!("{text} History preserved — searching for Device B to reconnect.")
                    } else {
                        text
                    };
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: msg,
                    });
                }
                self.mark_all_screens_dirty();
            }
            SerialEvent::Error(text) => {
                self.device_b
                    .clear_connection_session(DeviceBConnectionState::Error(text.clone()));
                self.notice = Some(Notice {
                    kind: NoticeKind::Error,
                    text,
                });
                self.mark_all_screens_dirty();
            }
        }
    }

    /// Processes a single serial line from verified Device B.
    /// Returns true if a new unique emergency request was recorded.
    pub fn handle_serial_line(&mut self, line: &str) -> bool {
        self.rx_blink_timer = 1.0;

        match parse_serial_line(line) {
            ParsedLine::DeviceBHello(identity) => {
                self.device_b.identity_verified = true;
                self.device_b.protocol_version = Some(identity.protocol_version);
                if identity.firmware_version.is_some() {
                    self.device_b.firmware_version = identity.firmware_version;
                }
                self.dirty_devices = true;
                false
            }
            ParsedLine::DeviceBFirmware(fw) => {
                self.device_b.firmware_version = Some(fw);
                self.dirty_devices = true;
                false
            }
            ParsedLine::Request(incoming) => {
                if incoming.implies_receiver_ready && !self.device_b.connection.is_ready() {
                    self.device_b
                        .mark_ready(Some("SX1278 listening".to_string()));
                    self.dirty_main = true;
                    self.dirty_deck = true;
                }

                if !self.seen_request_ids.insert(incoming.request_id.clone()) {
                    // Duplicate retry of an already-recorded request: never add a duplicate row,
                    // but update radio ACK status if Device B reported an outcome on this retry.
                    if incoming.radio_ack != RadioAckStatus::NotReported {
                        let sent_ok = incoming.radio_ack == RadioAckStatus::ReportedSent;
                        if let Some(req) = self.requests.iter_mut().find(|r| {
                            r.request_id == incoming.request_id && r.device_id == incoming.device_id
                        }) {
                            if req.radio_ack != incoming.radio_ack {
                                req.radio_ack = incoming.radio_ack;
                                self.dirty_main = true;
                            }
                        }
                        self.device_registry.record_radio_ack(
                            &incoming.device_id,
                            &incoming.request_id,
                            sent_ok,
                        );
                        self.dirty_devices = true;
                    }
                    return false;
                }

                let request = EmergencyRequest::from_incoming(incoming);
                if let Err(err) = append_request(&self.log_path, &request) {
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: format!("Request received, but CSV logging failed: {err}"),
                    });
                }

                self.device_b.record_lora_packet(&request);
                self.device_registry.record_live_request(&request);
                self.requests.push(request);
                self.history_scroll = 0;
                self.new_request_flash = 1.0;
                self.dirty_main = true;
                self.dirty_devices = true;
                true
            }
            ParsedLine::ReceiverReady(detail) => {
                self.device_b.mark_ready(detail);
                self.dirty_main = true;
                self.dirty_devices = true;
                self.dirty_deck = true;
                false
            }
            ParsedLine::ReceiverStatus(status) => {
                self.device_b.mark_status(status);
                self.dirty_devices = true;
                false
            }
            ParsedLine::ReceiverHeartbeat(info) => {
                self.device_b.record_heartbeat(info);
                self.dirty_devices = true;
                false
            }
            ParsedLine::DeviceBHeartbeat {
                uptime_secs,
                unique_requests,
            } => {
                self.device_b
                    .record_heartbeat(Some(format!("up {uptime_secs}s, {unique_requests} req")));
                if !self.device_b.connection.is_ready() {
                    self.device_b
                        .mark_ready(Some("SX1278 listening".to_string()));
                    self.dirty_main = true;
                    self.dirty_deck = true;
                }
                self.dirty_devices = true;
                false
            }
            ParsedLine::RadioAck(ack) => {
                let status = if ack.sent_ok {
                    RadioAckStatus::ReportedSent
                } else {
                    RadioAckStatus::ReportedFailed
                };
                if let Some(req) = self
                    .requests
                    .iter_mut()
                    .find(|r| r.request_id == ack.request_id && r.device_id == ack.device_id)
                {
                    req.radio_ack = status;
                    self.dirty_main = true;
                }
                self.device_registry
                    .record_radio_ack(&ack.device_id, &ack.request_id, ack.sent_ok);
                self.dirty_devices = true;
                false
            }
            ParsedLine::Malformed(_) => {
                self.malformed_count += 1;
                self.dirty_devices = true;
                false
            }
            ParsedLine::Ignored => false,
        }
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let query = self.search_query.trim().to_ascii_lowercase();

        self.requests
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, req)| {
                let type_matches = match self.type_filter {
                    TypeFilter::All => true,
                    TypeFilter::Sos => req.emergency_type == EmergencyType::Sos,
                    TypeFilter::Medical => req.emergency_type == EmergencyType::Medical,
                };
                if !type_matches {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                req.device_id.to_ascii_lowercase().contains(&query)
                    || req.request_id.to_ascii_lowercase().contains(&query)
                    || req.timestamp.to_ascii_lowercase().contains(&query)
                    || req
                        .emergency_type
                        .as_str()
                        .to_ascii_lowercase()
                        .contains(&query)
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    fn export_base_dir(&self) -> &Path {
        self.log_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    pub fn open_export_panel(&mut self) {
        if self.requests.is_empty() {
            self.notice = Some(Notice {
                kind: NoticeKind::Error,
                text: "No emergency records available to export yet.".to_string(),
            });
            self.dirty_main = true;
            return;
        }
        let suggested = suggested_export_path(self.export_base_dir());
        self.export_path_preview = suggested.display().to_string();
        self.export_panel_open = true;
        self.dirty_main = true;
        self.dirty_deck = true;
    }

    pub fn perform_export(&mut self) {
        let rows: Vec<EmergencyRequest> = if self.export_filtered_only {
            self.filtered_indices()
                .into_iter()
                .rev()
                .map(|i| self.requests[i].clone())
                .collect()
        } else {
            self.requests.clone()
        };

        let target = suggested_export_path(self.export_base_dir());
        match export_csv(&target, &rows, false) {
            Ok(count) => {
                self.export_panel_open = false;
                self.notice = Some(Notice {
                    kind: NoticeKind::Info,
                    text: format!("Saved {count} record(s) to {}", target.display()),
                });
            }
            Err(err) => {
                self.notice = Some(Notice {
                    kind: NoticeKind::Error,
                    text: err,
                });
            }
        }
        self.dirty_main = true;
        self.dirty_deck = true;
    }
}

fn execute_action(
    action: ConsoleAction,
    state: &mut DashboardState,
    camera_rig: &mut CameraRig,
    gfx: &mut GraphicsSettings,
    buttons_q: &mut Query<&mut PhysicalButton>,
) {
    for mut btn in buttons_q.iter_mut() {
        if btn.action == action {
            btn.press_t = 1.0;
        }
    }

    match action {
        ConsoleAction::SetCamera(preset) => {
            camera_rig.set_preset(preset);
            if preset == CameraPreset::Devices {
                if state.search_focused {
                    state.search_focused = false;
                    state.dirty_main = true;
                }
            }
            state.dirty_deck = true;
        }
        ConsoleAction::SetQuality(quality) => {
            if gfx.quality != quality {
                gfx.quality = quality;
                gfx.auto_detected = true;
                gfx.dirty = true;
                state.dirty_main = true;
            }
        }
        ConsoleAction::FocusDevice(focus) => {
            state.device_focus = focus;
            camera_rig.set_preset(CameraPreset::Devices);
            state.dirty_devices = true;
            state.dirty_deck = true;
        }
        ConsoleAction::SelectSenderIndex(idx) => {
            state.device_registry.select_sender_by_index(idx);
            state.dirty_devices = true;
        }
        ConsoleAction::ToggleAutoDiscover => {
            if state.device_b.auto_discover {
                state.disconnect_port();
            } else {
                state.start_auto_discovery();
            }
        }
        ConsoleAction::RefreshPorts => {
            if !state.device_b.connection.is_verified_connected() {
                state.refresh_ports();
                if state.device_b.auto_discover {
                    state.start_auto_discovery();
                }
            }
        }
        ConsoleAction::SelectPortIndex(idx) => {
            if !state.device_b.connection.is_verified_connected() {
                if let Some(port) = state.ports.get(idx) {
                    state.selected_port = Some(port.name.clone());
                    state.dirty_devices = true;
                }
            }
        }
        ConsoleAction::ToggleConnection => {
            if matches!(
                state.device_b.connection,
                DeviceBConnectionState::Disconnected | DeviceBConnectionState::Error(_)
            ) {
                if state.device_b.auto_discover || state.selected_port.is_none() {
                    state.start_auto_discovery();
                } else {
                    state.connect_selected_port();
                }
            } else {
                state.disconnect_port();
            }
        }
        ConsoleAction::SetFilter(filter) => {
            state.type_filter = filter;
            state.history_scroll = 0;
            state.dirty_main = true;
            state.dirty_deck = true;
        }
        ConsoleAction::ToggleSosFilter => {
            state.type_filter = if state.type_filter == TypeFilter::Sos {
                TypeFilter::All
            } else {
                TypeFilter::Sos
            };
            state.history_scroll = 0;
            state.dirty_main = true;
            state.dirty_deck = true;
        }
        ConsoleAction::ResetFilters => {
            state.search_query.clear();
            state.type_filter = TypeFilter::All;
            state.history_scroll = 0;
            state.dirty_main = true;
            state.dirty_deck = true;
        }
        ConsoleAction::FocusSearch => {
            state.search_focused = true;
            state.dirty_main = true;
        }
        ConsoleAction::ClearSearch => {
            state.search_query.clear();
            state.history_scroll = 0;
            state.dirty_main = true;
        }
        ConsoleAction::SelectRequestByIndex(idx) => {
            if let Some(req) = state.requests.get(idx) {
                state.selected_request_id = Some(req.request_id.clone());
                state.dirty_main = true;
            }
        }
        ConsoleAction::ClearSelection => {
            state.selected_request_id = None;
            state.dirty_main = true;
        }
        ConsoleAction::ToggleReviewedByIndex(idx) => {
            if let Some(req) = state.requests.get_mut(idx) {
                req.reviewed = !req.reviewed;
                state.dirty_main = true;
            }
        }
        ConsoleAction::ScrollHistory(delta) => {
            let visible = if state.export_panel_open || state.selected_request_id.is_some() {
                5
            } else {
                7
            };
            let max_scroll = state.filtered_indices().len().saturating_sub(visible);
            let next = (state.history_scroll as i32 + delta).clamp(0, max_scroll as i32) as usize;
            if next != state.history_scroll {
                state.history_scroll = next;
                state.dirty_main = true;
            }
        }
        ConsoleAction::OpenExport => {
            if state.export_panel_open {
                state.export_panel_open = false;
                state.dirty_main = true;
                state.dirty_deck = true;
            } else {
                state.open_export_panel();
            }
        }
        ConsoleAction::ToggleExportScope => {
            state.export_filtered_only = !state.export_filtered_only;
            state.dirty_main = true;
        }
        ConsoleAction::ConfirmExport => {
            state.perform_export();
        }
        ConsoleAction::CancelExport => {
            state.export_panel_open = false;
            state.dirty_main = true;
            state.dirty_deck = true;
        }
        ConsoleAction::DismissNotice => {
            state.notice = None;
            state.dirty_main = true;
        }
        ConsoleAction::OpenManual => {
            state.open_manual();
        }
    }
}

fn poll_serial_system(mut state: ResMut<DashboardState>) {
    let events = state.serial.poll_events();
    for event in events {
        state.apply_serial_event(event);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_3d_interaction_and_camera(
    window_q: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera3d>>,
    mut ray_cast: MeshRayCast,
    pick_targets: Query<(), With<PickTarget>>,
    screen_q: Query<&ScreenSurface>,
    mut buttons_q: Query<&mut PhysicalButton>,
    hardware_q: Query<&HardwareUnit>,
    book_q: Query<(), With<ManualBookTarget>>,
    hitbox_q: Query<(&ScreenHitbox, &ComputedNode, &UiGlobalTransform)>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut motion_reader: MessageReader<MouseMotion>,
    mut wheel_reader: MessageReader<MouseWheel>,
    mut state: ResMut<DashboardState>,
    mut camera_rig: ResMut<CameraRig>,
    mut gfx: ResMut<GraphicsSettings>,
) {
    // Drain mouse streams and skip 3D scene picking while the Manual Reader or Onboarding overlay is open
    if state.is_overlay_active() {
        motion_reader.clear();
        wheel_reader.clear();
        if state.hovered_book {
            state.hovered_book = false;
        }
        return;
    }

    // ---- Smooth 3D Camera Orbit & Pan (Right-drag or Middle-drag) ----
    let mut drag_delta = Vec2::ZERO;
    for ev in motion_reader.read() {
        drag_delta += ev.delta;
    }
    let orbiting =
        mouse_buttons.pressed(MouseButton::Right) || mouse_buttons.pressed(MouseButton::Middle);
    if orbiting && drag_delta != Vec2::ZERO {
        if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
            let right_vec =
                Vec3::new(camera_rig.target_yaw.cos(), 0.0, -camera_rig.target_yaw.sin());
            camera_rig.target_focus = (camera_rig.target_focus
                - right_vec * (drag_delta.x * 0.0022)
                + Vec3::Y * (drag_delta.y * 0.0022))
                .clamp(Vec3::new(-1.35, 0.78, -0.45), Vec3::new(1.30, 1.50, 0.45));
        } else {
            camera_rig.target_yaw =
                (camera_rig.target_yaw - drag_delta.x * 0.0042).clamp(-0.95, 0.95);
            camera_rig.target_pitch =
                (camera_rig.target_pitch + drag_delta.y * 0.0038).clamp(0.03, 0.78);
        }
    }

    // ---- Filtered 3D Raycast (ONLY against PickTarget meshes!) ----
    let mut new_hovered_physical: Option<ConsoleAction> = None;
    let mut new_hovered_screen: Option<(ScreenId, ConsoleAction)> = None;
    let mut hovered_screen_id: Option<ScreenId> = None;
    let mut hovered_hardware: Option<HardwareUnit> = None;
    let mut hovered_book = false;

    if !orbiting {
        if let (Ok(window), Ok((camera, cam_tf))) = (window_q.single(), camera_q.single()) {
            if let Some(cursor_pos) = window.cursor_position() {
                if let Ok(ray) = camera.viewport_to_world(cam_tf, cursor_pos) {
                    let filter = |entity: Entity| pick_targets.contains(entity);
                    let settings = MeshRayCastSettings::default().with_filter(&filter);
                    let hits = ray_cast.cast_ray(ray, &settings);

                    if let Some(&(entity, ref hit)) = hits.first() {
                        if let Ok(btn) = buttons_q.get(entity) {
                            new_hovered_physical = Some(btn.action);
                        } else if book_q.get(entity).is_ok() {
                            hovered_book = true;
                        } else if let Ok(&unit) = hardware_q.get(entity) {
                            hovered_hardware = Some(unit);
                        } else if let Ok(surface) = screen_q.get(entity) {
                            hovered_screen_id = Some(surface.id);
                            if let Some(uv) = hit.uv {
                                let pt = Vec2::new(
                                    uv.x * surface.width_px as f32,
                                    uv.y * surface.height_px as f32,
                                );
                                for (hb, computed, ui_tf) in &hitbox_q {
                                    if hb.screen == surface.id
                                        && computed.contains_point(*ui_tf, pt)
                                    {
                                        new_hovered_screen = Some((surface.id, hb.action));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    state.hovered_book = hovered_book;

    if state.hovered_physical_action != new_hovered_physical {
        state.hovered_physical_action = new_hovered_physical;
        state.dirty_deck = true;
    }
    if state.hovered_screen_action != new_hovered_screen {
        if let Some((old_screen, _)) = state.hovered_screen_action {
            state.mark_screen_dirty(old_screen);
        }
        if let Some((new_screen, _)) = new_hovered_screen {
            state.mark_screen_dirty(new_screen);
        }
        state.hovered_screen_action = new_hovered_screen;
    }

    // ---- Left-Click Dispatch ----
    if mouse_buttons.just_pressed(MouseButton::Left) {
        if hovered_book {
            state.open_manual();
        } else if let Some(action) = new_hovered_physical {
            execute_action(action, &mut state, &mut camera_rig, &mut gfx, &mut buttons_q);
        } else if let Some((_, action)) = new_hovered_screen {
            execute_action(action, &mut state, &mut camera_rig, &mut gfx, &mut buttons_q);
        } else if let Some(unit) = hovered_hardware {
            let focus = match unit {
                HardwareUnit::DeviceA => DeviceFocus::DeviceA,
                HardwareUnit::DeviceB => DeviceFocus::DeviceB,
            };
            execute_action(
                ConsoleAction::FocusDevice(focus),
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            );
        } else if state.search_focused {
            state.search_focused = false;
            state.dirty_main = true;
        }
    }

    // ---- Mouse Wheel: Scroll Requests Table OR Zoom 3D Camera ----
    let mut scroll_y = 0.0_f32;
    for ev in wheel_reader.read() {
        scroll_y += match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 32.0,
        };
    }

    if scroll_y.abs() > 0.01 {
        if hovered_screen_id == Some(ScreenId::MainMonitor) {
            let step = if scroll_y > 0.0 { -1 } else { 1 };
            execute_action(
                ConsoleAction::ScrollHistory(step),
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            );
        } else {
            camera_rig.target_distance =
                (camera_rig.target_distance - scroll_y * 0.16).clamp(1.10, 3.60);
        }
    }
}

fn handle_keyboard_input(
    mut key_reader: MessageReader<KeyboardInput>,
    mut state: ResMut<DashboardState>,
    mut camera_rig: ResMut<CameraRig>,
    mut gfx: ResMut<GraphicsSettings>,
    mut buttons_q: Query<&mut PhysicalButton>,
) {
    for ev in key_reader.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }

        // ---- 1. Manual Reader keyboard navigation & search ----
        if state.manual_open {
            if state.manual_search_focused {
                match &ev.logical_key {
                    Key::Escape | Key::Enter => {
                        state.manual_search_focused = false;
                        state.dirty_overlay = true;
                    }
                    Key::Backspace => {
                        if state.manual_search_query.pop().is_some() {
                            state.dirty_overlay = true;
                        }
                    }
                    _ => {
                        if let Some(txt) = &ev.text {
                            for ch in txt.chars() {
                                if !ch.is_control() && state.manual_search_query.len() < 48 {
                                    state.manual_search_query.push(ch);
                                    state.dirty_overlay = true;
                                }
                            }
                        }
                    }
                }
                continue;
            }

            match ev.key_code {
                KeyCode::Escape => state.close_manual(),
                KeyCode::ArrowRight | KeyCode::PageDown => state.manual_next_page(),
                KeyCode::ArrowLeft | KeyCode::PageUp => state.manual_prev_page(),
                KeyCode::Slash => {
                    state.manual_search_focused = true;
                    state.dirty_overlay = true;
                }
                _ => {}
            }
            continue;
        }

        // ---- 2. First-launch Onboarding keyboard navigation ----
        if state.onboarding_open {
            match ev.key_code {
                KeyCode::Escape => state.complete_onboarding(),
                KeyCode::ArrowRight | KeyCode::Enter => {
                    if state.onboarding_step + 1 < ONBOARDING_STEPS.len() {
                        state.onboarding_step += 1;
                        state.dirty_overlay = true;
                    } else {
                        state.complete_onboarding();
                    }
                }
                KeyCode::ArrowLeft => {
                    if state.onboarding_step > 0 {
                        state.onboarding_step -= 1;
                        state.dirty_overlay = true;
                    }
                }
                _ => {}
            }
            continue;
        }

        // ---- 3. Main Screen Search text entry ----
        if state.search_focused {
            match &ev.logical_key {
                Key::Escape | Key::Enter => {
                    state.search_focused = false;
                    state.dirty_main = true;
                }
                Key::Backspace => {
                    if state.search_query.pop().is_some() {
                        state.history_scroll = 0;
                        state.dirty_main = true;
                    }
                }
                _ => {
                    if let Some(txt) = &ev.text {
                        for ch in txt.chars() {
                            if !ch.is_control() && state.search_query.len() < 48 {
                                state.search_query.push(ch);
                                state.history_scroll = 0;
                                state.dirty_main = true;
                            }
                        }
                    }
                }
            }
            continue;
        }

        // ---- 4. Global 3D Workstation Shortcuts ----
        match ev.key_code {
            KeyCode::Digit1 | KeyCode::KeyH | KeyCode::KeyR => execute_action(
                ConsoleAction::SetCamera(CameraPreset::Home),
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            ),
            KeyCode::Digit2 => execute_action(
                ConsoleAction::SetCamera(CameraPreset::Main),
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            ),
            KeyCode::Digit3 => execute_action(
                ConsoleAction::SetCamera(CameraPreset::Devices),
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            ),
            KeyCode::KeyM | KeyCode::F1 => execute_action(
                ConsoleAction::OpenManual,
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            ),
            KeyCode::Slash => execute_action(
                ConsoleAction::FocusSearch,
                &mut state,
                &mut camera_rig,
                &mut gfx,
                &mut buttons_q,
            ),
            KeyCode::Escape => {
                if state.export_panel_open {
                    execute_action(
                        ConsoleAction::CancelExport,
                        &mut state,
                        &mut camera_rig,
                        &mut gfx,
                        &mut buttons_q,
                    );
                } else if state.selected_request_id.is_some() {
                    execute_action(
                        ConsoleAction::ClearSelection,
                        &mut state,
                        &mut camera_rig,
                        &mut gfx,
                        &mut buttons_q,
                    );
                }
            }
            _ => {}
        }
    }
}

fn resolve_assets_dir() -> String {
    if Path::new("dashboard/assets").is_dir() {
        "dashboard/assets".to_string()
    } else if Path::new("assets").is_dir() {
        "assets".to_string()
    } else {
        concat!(env!("CARGO_MANIFEST_DIR"), "/assets").to_string()
    }
}

fn main() {
    let mut initial_state = DashboardState::with_log_path(default_log_path());
    initial_state.refresh_ports();
    initial_state.start_auto_discovery();

    App::new()
        .add_plugins((
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "RESCUE-LINK — 3D Emergency Monitoring Station".to_string(),
                        resolution: WindowResolution::new(1360, 820),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                        power_preference: PowerPreference::from_env()
                            .unwrap_or(PowerPreference::LowPower),
                        ..default()
                    })),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: resolve_assets_dir(),
                    ..default()
                }),
            FrameTimeDiagnosticsPlugin::default(),
        ))
        .insert_resource(DirectionalLightShadowMap { size: 1024 })
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.88, 0.91, 0.96),
            brightness: 125.0,
            affects_lightmapped_meshes: true,
        })
        .insert_resource(GraphicsSettings::default())
        .insert_resource(CameraRig::default())
        .insert_resource(initial_state)
        .add_systems(Startup, (setup_command_station, setup_3d_ui_roots).chain())
        .add_systems(
            Update,
            (
                poll_serial_system,
                handle_overlay_interactions,
                handle_keyboard_input,
                handle_3d_interaction_and_camera,
                apply_graphics_quality,
                animate_station_systems,
                sync_3d_screens,
                sync_overlay_ui,
                update_screen_animations_and_camera_sleep,
            )
                .chain(),
        )
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::DeviceASenderStatus;
    use crate::serial::{DiscoveryConfig, PortEnumerator};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn unique_temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rescue_link_suite_{label}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn fast_discovery_config() -> DiscoveryConfig {
        DiscoveryConfig {
            baud_rate: DEFAULT_BAUD_RATE,
            scan_interval: Duration::from_millis(30),
            verify_timeout: Duration::from_millis(280),
            probe_retry_delay: Duration::from_millis(70),
            reject_cooldown: Duration::from_millis(300),
            reset_on_probe: false,
            passive_listen_timeout: Duration::from_millis(900),
        }
    }

    #[test]
    fn deduplicates_retries_tracks_multiple_senders_and_separates_ack_from_review() {
        let dir = unique_temp_dir("dedup_multi");
        let log_path = dir.join("emergency_log.csv");

        let mut state = DashboardState::with_log_path(log_path.clone());
        assert!(state.handle_serial_line("REQ|NODE01|9F3A12C4-0001|SOS|-64"));
        assert!(!state.handle_serial_line("REQ|NODE01|9F3A12C4-0001|SOS|-64"));
        assert!(!state.handle_serial_line("REQ|NODE01|9F3A12C4-0001|SOS|-68"));
        assert!(state.handle_serial_line("REQ|NODE02|AAAA0002-0001|MEDICAL"));
        assert!(!state.handle_serial_line("ACK_SENT|NODE01|9F3A12C4-0001|OK"));

        assert_eq!(state.requests.len(), 2);
        assert_eq!(state.requests[0].emergency_type, EmergencyType::Sos);
        assert_eq!(state.requests[0].rssi, Some(-64));
        assert_eq!(state.requests[0].radio_ack, RadioAckStatus::ReportedSent);
        assert!(!state.requests[0].reviewed, "Radio ACK must NEVER mark human review");

        assert_eq!(state.requests[1].device_id, "NODE02");
        assert_eq!(state.requests[1].emergency_type, EmergencyType::Medical);
        assert_eq!(state.requests[1].rssi, None);

        // Device A registry dynamically tracks both real nodes
        assert_eq!(state.device_registry.senders.len(), 2);
        assert_eq!(state.device_registry.senders[0].device_id, "NODE02");
        assert_eq!(state.device_registry.senders[1].device_id, "NODE01");
        assert_eq!(
            state.device_registry.senders[1].last_ack_status,
            RadioAckStatus::ReportedSent
        );

        let reloaded = load_history(&log_path);
        assert_eq!(reloaded.requests.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn filters_by_type_and_search_query() {
        let dir = unique_temp_dir("filter");
        let log_path = dir.join("emergency_log.csv");

        let mut state = DashboardState::with_log_path(log_path);
        state.handle_serial_line("REQ|NODE01|AAAA0001-0001|SOS|-60");
        state.handle_serial_line("REQ|NODE02|BBBB0002-0002|MEDICAL|-75");

        state.type_filter = TypeFilter::Sos;
        assert_eq!(state.filtered_indices().len(), 1);
        assert_eq!(state.requests[state.filtered_indices()[0]].device_id, "NODE01");

        state.type_filter = TypeFilter::Medical;
        assert_eq!(state.filtered_indices().len(), 1);
        assert_eq!(state.requests[state.filtered_indices()[0]].device_id, "NODE02");

        state.type_filter = TypeFilter::All;
        state.search_query = "bbbb0002".to_string();
        assert_eq!(state.filtered_indices().len(), 1);
        assert_eq!(state.requests[state.filtered_indices()[0]].device_id, "NODE02");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_book_navigation_progress_persistence_and_onboarding() {
        let dir = unique_temp_dir("manual_prefs");
        let log_path = dir.join("emergency_log.csv");

        let mut state = DashboardState::with_log_path(log_path.clone());
        assert!(state.onboarding_open, "First launch should offer onboarding");
        state.complete_onboarding();
        assert!(!state.onboarding_open);

        // Open book with reduced motion -> opens immediately
        state.prefs.reduced_motion = true;
        state.persist_prefs();
        state.open_manual();
        assert!(state.manual_open);

        // Jump to Chapter 5 (index 4) and turn to Page 2 (index 1)
        state.set_manual_location(4, 0);
        state.manual_next_page();
        assert_eq!((state.manual_chapter, state.manual_page), (4, 1));
        state.close_manual();
        assert!(!state.manual_open);

        // Relaunch dashboard and verify remembered chapter/page & skipped onboarding
        let relaunched = DashboardState::with_log_path(log_path);
        assert!(!relaunched.onboarding_open);
        assert_eq!((relaunched.manual_chapter, relaunched.manual_page), (4, 1));
        assert!(relaunched.prefs.reduced_motion);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn full_auto_discovery_invalid_usb_rejection_disconnect_and_reconnect_e2e() {
        use serialport::SerialPort;
        use std::io::{Read, Write};

        let dir = unique_temp_dir("auto_e2e");
        let log_path = dir.join("emergency_log.csv");
        let mock_ports: Arc<Mutex<Vec<PortInfo>>> = Arc::new(Mutex::new(Vec::new()));
        let enum_ports = Arc::clone(&mock_ports);
        let enumerator: PortEnumerator = Arc::new(move || Ok(enum_ports.lock().unwrap().clone()));

        let serial = SerialManager::with_enumerator(enumerator, fast_discovery_config());
        let mut state = DashboardState::with_log_and_serial(log_path.clone(), serial);
        state.start_auto_discovery();

        // 1. Starts before Device B is connected -> Searching
        assert_eq!(state.device_b.connection, DeviceBConnectionState::Searching);

        // 2. Invalid USB device plugged in -> rejected safely, never Connected
        let (mut invalid_m, invalid_s) = serialport::TTYPort::pair().expect("invalid PTY");
        let invalid_name = invalid_s.name().expect("invalid name");
        let invalid_thread = std::thread::spawn(move || {
            let _ = invalid_m.write_all(b"RANDOM_GPS_NMEA_DATA\n");
            let _ = invalid_m.flush();
            std::thread::sleep(Duration::from_millis(380));
            drop(invalid_m);
        });
        mock_ports.lock().unwrap().push(PortInfo {
            name: invalid_name.clone(),
            label: format!("{invalid_name} (Unknown USB)"),
            is_usb: true,
        });

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && state.device_b.last_probe_note.is_none() {
            for ev in state.serial.poll_events() {
                state.apply_serial_event(ev);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(!state.device_b.connection.is_verified_connected());
        assert!(state.device_b.last_probe_note.is_some());
        let _ = invalid_thread.join();
        drop(invalid_s);

        // 3. Genuine Device B connected after startup -> verified handshake -> Ready -> SOS & Medical
        let (mut m1, s1) = serialport::TTYPort::pair().expect("devB PTY 1");
        let p1 = s1.name().expect("devB p1");
        m1.set_timeout(Duration::from_millis(100)).unwrap();

        let dev_b_1 = std::thread::spawn(move || {
            let mut buf = [0u8; 128];
            let mut acc = String::new();
            let dl = Instant::now() + Duration::from_secs(2);
            while Instant::now() < dl {
                if let Ok(n) = m1.read(&mut buf) {
                    acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if acc.contains("HOST|RESCUE_LINK|DASHBOARD|1") {
                        m1.write_all(
                            b"HELLO|RESCUE_LINK|DEVICE_B|1|0.2.0\n\
                              STATUS|DEVICE_B|READY|SX1278 433MHz\n\
                              HEARTBEAT|DEVICE_B|ok\n\
                              REQ|NODE01|ABCD1234-0001|SOS|-66\n\
                              REQ|NODE01|ABCD1234-0001|SOS|-66\n\
                              ACK_SENT|NODE01|ABCD1234-0001|OK\n\
                              REQ|NODE02|BBBB2222-0001|MEDICAL|-74\n",
                        )
                        .unwrap();
                        m1.flush().unwrap();
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(260));
            drop(m1); // Unplug Device B while monitoring
        });

        *mock_ports.lock().unwrap() = vec![PortInfo {
            name: p1.clone(),
            label: format!("{p1} (ESP32 Device B)"),
            is_usb: true,
        }];

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_ready = false;
        while Instant::now() < deadline
            && (state.requests.len() < 2
                || !saw_ready
                || state.device_b.connection.is_verified_connected())
        {
            for ev in state.serial.poll_events() {
                state.apply_serial_event(ev);
                if state.device_b.connection.is_ready() {
                    saw_ready = true;
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        let _ = dev_b_1.join();
        drop(s1);

        assert!(saw_ready, "Device B must reach verified Ready state");
        assert_eq!(state.requests.len(), 2, "Duplicate SOS must be deduplicated");
        assert_eq!(state.device_registry.senders.len(), 2);
        // After unplug, history is preserved and dashboard returns to Searching
        assert_eq!(state.device_b.connection, DeviceBConnectionState::Searching);
        assert!(!state.device_b.identity_verified);

        // 4. Device B reconnected on a new port -> automatically re-verifies and receives a 3rd alert
        let (mut m2, s2) = serialport::TTYPort::pair().expect("devB PTY 2");
        let p2 = s2.name().expect("devB p2");
        m2.set_timeout(Duration::from_millis(100)).unwrap();

        let dev_b_2 = std::thread::spawn(move || {
            let mut buf = [0u8; 128];
            let mut acc = String::new();
            let dl = Instant::now() + Duration::from_secs(2);
            while Instant::now() < dl {
                if let Ok(n) = m2.read(&mut buf) {
                    acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if acc.contains("HOST|RESCUE_LINK|DASHBOARD|1") {
                        m2.write_all(
                            b"HELLO|RESCUE_LINK|DEVICE_B|1|0.2.0\n\
                              STATUS|DEVICE_B|READY|SX1278 433MHz\n\
                              REQ|NODE03|EF001122-0001|SOS|-79\n",
                        )
                        .unwrap();
                        m2.flush().unwrap();
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(250));
            drop(m2);
        });

        *mock_ports.lock().unwrap() = vec![PortInfo {
            name: p2,
            label: "Device B Reconnected".to_string(),
            is_usb: true,
        }];

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && state.requests.len() < 3 {
            for ev in state.serial.poll_events() {
                state.apply_serial_event(ev);
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        let _ = dev_b_2.join();
        drop(s2);
        state.disconnect_port();

        assert_eq!(state.requests.len(), 3);
        assert_eq!(state.device_registry.senders.len(), 3);
        assert_eq!(
            state.device_registry.senders[0].status(),
            DeviceASenderStatus::MessageReceived
        );

        let reloaded = load_history(&log_path);
        assert_eq!(reloaded.requests.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn book_hinge_animation_opens_and_closes_and_respects_reduced_motion() {
        let dir = unique_temp_dir("book_anim");
        let log_path = dir.join("emergency_log.csv");
        let mut initial = DashboardState::with_log_path(log_path);
        initial.complete_onboarding();
        assert!(!initial.prefs.reduced_motion);

        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(CameraRig::default());
        world.insert_resource(GraphicsSettings::default());
        world.insert_resource(initial);
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_millis(50));
        world.insert_resource(time);

        let mut startup = Schedule::default();
        startup.add_systems(setup_command_station);
        startup.run(&mut world);

        // Trigger book click (normal motion -> animates hinge smoothly, then opens manual)
        world.resource_mut::<DashboardState>().open_manual();
        assert!(world.resource::<DashboardState>().manual_opening);
        assert!(!world.resource::<DashboardState>().manual_open);

        let mut update = Schedule::default();
        update.add_systems(animate_station_systems);
        for _ in 0..8 {
            world
                .resource_mut::<Time<()>>()
                .advance_by(Duration::from_millis(45));
            update.run(&mut world);
        }

        assert!(
            world.resource::<DashboardState>().manual_open,
            "Book opening animation should transition to manual_open=true"
        );
        let open_rot = world
            .query_filtered::<&Transform, With<scene::ManualBookCoverPivot>>()
            .single(&world)
            .unwrap()
            .rotation;
        assert!(
            open_rot.angle_between(Quat::IDENTITY) > 1.0,
            "3D book cover should rotate open around spine hinge"
        );

        // Close manual and verify cover smoothly returns flat
        world.resource_mut::<DashboardState>().close_manual();
        for _ in 0..10 {
            world
                .resource_mut::<Time<()>>()
                .advance_by(Duration::from_millis(45));
            update.run(&mut world);
        }
        let closed_rot = world
            .query_filtered::<&Transform, With<scene::ManualBookCoverPivot>>()
            .single(&world)
            .unwrap()
            .rotation;
        assert!(
            closed_rot.angle_between(Quat::IDENTITY) < 0.05,
            "3D book cover should return flat when manual closes"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn measures_optimized_3d_scene_metrics_and_idle_camera_sleep() {
        use bevy::light::NotShadowCaster;

        let dir = unique_temp_dir("scene_metrics");
        let log_path = dir.join("emergency_log.csv");
        let mut initial = DashboardState::with_log_path(log_path);
        initial.complete_onboarding();

        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(CameraRig::default());
        world.insert_resource(GraphicsSettings::default());
        world.insert_resource(initial);
        world.insert_resource(Time::<()>::default());
        world.insert_resource(bevy::diagnostic::DiagnosticsStore::default());
        world.insert_resource(ui_3d::ScreenRenderSchedule::default());

        let mut startup = Schedule::default();
        startup.add_systems(setup_command_station);
        startup.run(&mut world);

        let total_meshes = world.query::<&Mesh3d>().iter(&world).count();
        let non_shadow_meshes = world
            .query_filtered::<&Mesh3d, With<NotShadowCaster>>()
            .iter(&world)
            .count();
        let shadow_casters = total_meshes - non_shadow_meshes;
        let pick_targets = world.query::<&PickTarget>().iter(&world).count();
        let offscreen_cameras = world.query::<&Camera2d>().iter(&world).count();
        let overlay_roots = world.query::<&ui_overlay::OverlayRoot>().iter(&world).count();
        let total_offscreen_pixels: u64 = world
            .query::<&ScreenSurface>()
            .iter(&world)
            .map(|s| s.width_px as u64 * s.height_px as u64)
            .sum();

        // Run 10 frames of idle update and verify ALL offscreen Camera2d targets sleep (is_active == false)
        let mut update = Schedule::default();
        update.add_systems((
            animate_station_systems,
            update_screen_animations_and_camera_sleep,
        ));
        for _ in 0..10 {
            update.run(&mut world);
        }

        let active_offscreen_when_idle = world
            .query_filtered::<&Camera, With<Camera2d>>()
            .iter(&world)
            .filter(|c| c.is_active)
            .count();

        // Benchmark 1,000 idle update ticks on CPU
        let start = Instant::now();
        for _ in 0..1000 {
            update.run(&mut world);
        }
        let elapsed_us = start.elapsed().as_micros();
        let avg_tick_us = elapsed_us as f64 / 1000.0;

        println!(
            "[PERF] total_3d_meshes={total_meshes}, shadow_casters={shadow_casters}, \
             pick_targets={pick_targets}, offscreen_cams={offscreen_cameras}, \
             offscreen_px={total_offscreen_pixels}, idle_active_offscreen_cams={active_offscreen_when_idle}, \
             overlay_roots_when_closed={overlay_roots}, avg_idle_update_us={avg_tick_us:.2}"
        );

        assert!(total_meshes <= 80, "Expected lean 3D scene, got {total_meshes} meshes");
        assert!(shadow_casters <= 16, "Expected minimal shadow casters, got {shadow_casters}");
        assert_eq!(pick_targets, 14, "Expected exactly 14 interactive PickTarget meshes");
        assert_eq!(offscreen_cameras, 4);
        assert_eq!(overlay_roots, 0, "Manual/Onboarding overlay must have 0 entities when closed");
        assert_eq!(
            active_offscreen_when_idle, 0,
            "All offscreen UI cameras must sleep when screens are clean"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn real_device_a_and_b_firmware_auto_discovery_and_event_processing() {
        use serialport::SerialPort;
        use std::io::Write;

        let dir = unique_temp_dir("real_fw_ab");
        let log_path = dir.join("emergency_log.csv");

        // Port 0: real Device A firmware output (must be skipped, never connected as Device B)
        let (mut dev_a_m, dev_a_s) = serialport::TTYPort::pair().expect("devA PTY");
        let dev_a_port = dev_a_s.name().expect("devA name");
        let dev_a_thread = std::thread::spawn(move || {
            let _ = dev_a_m.write_all(
                b"=== RESCUE-LINK Device A (emergency transmitter) ===\n\
                  Firmware 0.1.0 | device id NODE01\n\
                  [RADIO] freq 433.000 MHz | SF9 | BW 125000 Hz | CR 4/5 | sync 0x12 | TX 10 dBm\n\
                  [RADIO] SX1278 initialised OK, listening\n\
                  [SYS] session 9F3A12C4 | SOS=GPIO32 MEDICAL=GPIO33\n\
                  [SYS] idle, waiting for button press\n",
            );
            let _ = dev_a_m.flush();
            std::thread::sleep(Duration::from_millis(800));
            drop(dev_a_m);
        });

        // Port 1: real Device B firmware output (NO HELLO| handshake, uses EVENT| and HB|)
        let (mut dev_b_m, dev_b_s) = serialport::TTYPort::pair().expect("devB PTY");
        let dev_b_port = dev_b_s.name().expect("devB name");
        let dev_b_thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            let _ = dev_b_m.write_all(
                b"\n\
                  === RESCUE-LINK Device B (rescue station) ===\n\
                  Firmware 0.1.0\n\
                  [RADIO] freq 433.000 MHz | SF9 | BW 125000 Hz | CR 4/5 | sync 0x12 | TX 10 dBm\n\
                  [RADIO] SX1278 initialised OK, listening for requests\n\
                  [REQ] SOS from NODE01 id 9F3A12C4-0001 (RSSI -62 dBm, SNR 9.5 dB)\n\
                  [ACK] send ERROR: TX timeout\n\
                  EVENT|NODE01|9F3A12C4-0001|SOS|-62|9.5|0|0\n\
                  [REQ] SOS from NODE01 id 9F3A12C4-0001 [duplicate retry] (RSSI -60 dBm, SNR 9.0 dB)\n\
                  [ACK] sent: ACK|NODE01|9F3A12C4-0001\n\
                  EVENT|NODE01|9F3A12C4-0001|SOS|-60|9.0|1|1\n\
                  [REQ] MEDICAL from NODE01 id 9F3A12C4-0002 (RSSI -71 dBm, SNR 7.5 dB)\n\
                  [ACK] sent: ACK|NODE01|9F3A12C4-0002\n\
                  EVENT|NODE01|9F3A12C4-0002|MEDICAL|-71|7.5|0|1\n\
                  HB|30|2\n",
            );
            let _ = dev_b_m.flush();
            std::thread::sleep(Duration::from_millis(700));
            drop(dev_b_m);
        });

        let ports = vec![
            PortInfo {
                name: dev_a_port.clone(),
                label: format!("{dev_a_port} (Device A)"),
                is_usb: true,
            },
            PortInfo {
                name: dev_b_port.clone(),
                label: format!("{dev_b_port} (Device B)"),
                is_usb: true,
            },
        ];
        let enumerator: PortEnumerator = Arc::new(move || Ok(ports.clone()));
        let serial = SerialManager::with_enumerator(enumerator, fast_discovery_config());
        let mut state = DashboardState::with_log_and_serial(log_path.clone(), serial);
        state.start_auto_discovery();

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_ready = false;
        let mut connected_port = None;
        let mut saw_firmware = None;
        let mut saw_heartbeat = None;

        while Instant::now() < deadline
            && (state.requests.len() < 2
                || !saw_ready
                || saw_firmware.is_none()
                || saw_heartbeat.is_none())
        {
            for ev in state.serial.poll_events() {
                state.apply_serial_event(ev);
                if state.device_b.connection.is_ready() {
                    saw_ready = true;
                    connected_port = state
                        .device_b
                        .connection
                        .port_name()
                        .map(|s| s.to_string());
                }
                if state.device_b.firmware_version.is_some() {
                    saw_firmware = state.device_b.firmware_version.clone();
                }
                if state.device_b.last_heartbeat.is_some() {
                    saw_heartbeat = state.device_b.last_heartbeat.clone();
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        state.disconnect_port();
        let _ = dev_a_thread.join();
        let _ = dev_b_thread.join();
        drop(dev_a_s);
        drop(dev_b_s);

        assert!(saw_ready, "Real Device B firmware must reach Ready state");
        assert_eq!(
            connected_port.as_deref(),
            Some(dev_b_port.as_str()),
            "Must attach to Device B port and skip Device A port"
        );
        assert_eq!(saw_firmware.as_deref(), Some("0.1.0"));
        assert!(
            saw_heartbeat
                .as_deref()
                .is_some_and(|hb| hb.contains("up 30s, 2 req")),
            "Expected HB|30|2 heartbeat, got {saw_heartbeat:?}"
        );
        assert_eq!(
            state.requests.len(),
            2,
            "Duplicate retry EVENT| must be deduplicated"
        );
        assert_eq!(state.requests[0].emergency_type, EmergencyType::Sos);
        assert_eq!(state.requests[0].rssi, Some(-62));
        assert_eq!(state.requests[0].snr_tenths, Some(95));
        assert_eq!(
            state.requests[0].radio_ack,
            RadioAckStatus::ReportedSent,
            "Retry ACK=1 must upgrade request's radio_ack from Failed to Sent"
        );
        assert_eq!(state.requests[1].emergency_type, EmergencyType::Medical);
        assert_eq!(state.requests[1].rssi, Some(-71));
        assert_eq!(state.requests[1].snr_tenths, Some(75));
        assert_eq!(state.requests[1].radio_ack, RadioAckStatus::ReportedSent);

        assert_eq!(state.device_registry.senders.len(), 1);
        assert_eq!(state.device_registry.senders[0].device_id, "NODE01");
        assert_eq!(
            state.device_registry.senders[0].status(),
            DeviceASenderStatus::MessageReceived
        );
        assert_eq!(state.device_registry.senders[0].total_requests, 2);

        let reloaded = load_history(&log_path);
        assert_eq!(reloaded.requests.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn silent_already_booted_device_b_connects_on_first_event_without_losing_it() {
        use serialport::SerialPort;
        use std::io::Write;

        let dir = unique_temp_dir("silent_dev_b");
        let log_path = dir.join("emergency_log.csv");

        let (mut dev_b_m, dev_b_s) = serialport::TTYPort::pair().expect("silent devB PTY");
        let dev_b_port = dev_b_s.name().expect("silent devB name");

        // Stay completely silent past verify_timeout (280ms), then emit ONLY one EVENT| line
        let dev_b_thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            let _ = dev_b_m.write_all(b"EVENT|NODE01|CAFEBABE-0001|SOS|-58|10.5|0|1\n");
            let _ = dev_b_m.flush();
            std::thread::sleep(Duration::from_millis(350));
            drop(dev_b_m);
        });

        let ports = vec![PortInfo {
            name: dev_b_port.clone(),
            label: format!("{dev_b_port} (Already-booted Device B)"),
            is_usb: true,
        }];
        let enumerator: PortEnumerator = Arc::new(move || Ok(ports.clone()));
        let serial = SerialManager::with_enumerator(enumerator, fast_discovery_config());
        let mut state = DashboardState::with_log_and_serial(log_path.clone(), serial);
        state.start_auto_discovery();

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_ready = false;
        while Instant::now() < deadline && (state.requests.is_empty() || !saw_ready) {
            for ev in state.serial.poll_events() {
                state.apply_serial_event(ev);
                if state.device_b.connection.is_ready() {
                    saw_ready = true;
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        state.disconnect_port();
        let _ = dev_b_thread.join();
        drop(dev_b_s);

        assert!(saw_ready, "Silent Device B must reach Ready on first EVENT|");
        assert_eq!(
            state.requests.len(),
            1,
            "First EVENT| triggering connection must not be dropped"
        );
        assert_eq!(state.requests[0].request_id, "CAFEBABE-0001");
        assert_eq!(state.requests[0].rssi, Some(-58));
        assert_eq!(state.requests[0].snr_tenths, Some(105));
        assert_eq!(state.requests[0].radio_ack, RadioAckStatus::ReportedSent);
        assert_eq!(state.device_registry.senders[0].device_id, "NODE01");
        let _ = fs::remove_dir_all(&dir);
    }
}
