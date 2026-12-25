use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serialport::{SerialPort, SerialPortType};

use crate::protocol::{
    infer_device_b_identity, is_device_a_signature, DeviceBIdentity, DASHBOARD_HANDSHAKE_LINE,
};

pub const DEFAULT_BAUD_RATE: u32 = 115_200;

const READ_TIMEOUT: Duration = Duration::from_millis(80);
const PASSIVE_READ_TIMEOUT: Duration = Duration::from_millis(40);
const ESP_RESET_PULSE: Duration = Duration::from_millis(80);
const MAX_LINE_BYTES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortInfo {
    pub name: String,
    pub label: String,
    pub is_usb: bool,
}

#[derive(Clone, Debug)]
pub struct DiscoveryConfig {
    pub baud_rate: u32,
    pub scan_interval: Duration,
    pub verify_timeout: Duration,
    pub probe_retry_delay: Duration,
    pub reject_cooldown: Duration,
    pub reset_on_probe: bool,
    pub passive_listen_timeout: Duration,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            baud_rate: DEFAULT_BAUD_RATE,
            scan_interval: Duration::from_millis(1200),
            verify_timeout: Duration::from_millis(3200),
            probe_retry_delay: Duration::from_millis(450),
            reject_cooldown: Duration::from_secs(6),
            reset_on_probe: true,
            passive_listen_timeout: Duration::from_secs(35),
        }
    }
}

#[derive(Debug)]
pub enum SerialEvent {
    PortsUpdated(Vec<PortInfo>),
    Searching,
    PortDetected {
        port: String,
    },
    Verifying {
        port: String,
    },
    Connecting {
        port: String,
    },
    VerifiedConnected {
        port: String,
        baud_rate: u32,
        identity: DeviceBIdentity,
    },
    VerificationRejected {
        port: String,
        reason: String,
    },
    LineReceived(String),
    Disconnected {
        reason: Option<String>,
        will_retry: bool,
    },
    Error(String),
}

pub type PortEnumerator = Arc<dyn Fn() -> Result<Vec<PortInfo>, String> + Send + Sync>;

fn looks_like_usb_serial_port(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("ttyusb")
        || lower.contains("ttyacm")
        || lower.contains("cu.usb")
        || lower.contains("cu.slab")
        || lower.contains("cu.wchusb")
}

/// Lists available serial ports on the system, sorting USB serial adapters first.
pub fn list_ports() -> Result<Vec<PortInfo>, String> {
    let ports = serialport::available_ports()
        .map_err(|err| format!("Failed to list serial ports: {err}"))?;

    let mut result: Vec<PortInfo> = ports
        .into_iter()
        .map(|port| {
            let (is_usb, detail) = match port.port_type {
                SerialPortType::UsbPort(info) => {
                    let mut parts = Vec::new();
                    if let Some(product) = info.product {
                        let product = product.trim();
                        if !product.is_empty() {
                            parts.push(product.to_string());
                        }
                    }
                    if let Some(mfg) = info.manufacturer {
                        let mfg = mfg.trim();
                        if !mfg.is_empty() && !parts.iter().any(|p| p == mfg) {
                            parts.push(mfg.to_string());
                        }
                    }
                    let detail = if parts.is_empty() {
                        "USB Serial".to_string()
                    } else {
                        parts.join(" - ")
                    };
                    (true, detail)
                }
                SerialPortType::PciPort => (false, "PCI Serial".to_string()),
                SerialPortType::BluetoothPort => (false, "Bluetooth".to_string()),
                SerialPortType::Unknown => {
                    if looks_like_usb_serial_port(&port.port_name) {
                        (true, "USB Serial".to_string())
                    } else {
                        (false, "Serial Port".to_string())
                    }
                }
            };

            let label = format!("{} ({})", port.port_name, detail);
            PortInfo {
                name: port.port_name,
                label,
                is_usb,
            }
        })
        .collect();

    result.sort_by(|a, b| b.is_usb.cmp(&a.is_usb).then_with(|| a.name.cmp(&b.name)));
    Ok(result)
}

pub struct SerialManager {
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    rx: Option<Mutex<mpsc::Receiver<SerialEvent>>>,
    enumerator: PortEnumerator,
    config: DiscoveryConfig,
}

impl SerialManager {
    pub fn new() -> Self {
        Self::with_enumerator(Arc::new(list_ports), DiscoveryConfig::default())
    }

    pub fn with_enumerator(enumerator: PortEnumerator, config: DiscoveryConfig) -> Self {
        Self {
            stop_flag: None,
            worker: None,
            rx: None,
            enumerator,
            config,
        }
    }

    /// Starts automatic USB port discovery, Device B identity verification, and auto-reconnection
    /// on a dedicated background thread (never blocks the 3D render loop).
    pub fn start_auto_discovery(&mut self) {
        self.disconnect();

        let (tx, rx) = mpsc::channel();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop_flag);
        let enumerator = Arc::clone(&self.enumerator);
        let config = self.config.clone();

        let worker = thread::spawn(move || {
            run_auto_discovery_loop(enumerator, config, worker_stop, tx);
        });

        self.stop_flag = Some(stop_flag);
        self.worker = Some(worker);
        self.rx = Some(Mutex::new(rx));
    }

    /// Manually connects to a specific port and runs Device B handshake identity verification.
    pub fn connect_manual(&mut self, port_name: String, baud_rate: u32) {
        self.disconnect();

        let (tx, rx) = mpsc::channel();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop_flag);
        let mut config = self.config.clone();
        config.baud_rate = baud_rate;

        let worker = thread::spawn(move || {
            run_manual_session(port_name, config, worker_stop, tx);
        });

        self.stop_flag = Some(stop_flag);
        self.worker = Some(worker);
        self.rx = Some(Mutex::new(rx));
    }

    /// Stops any active discovery or serial reader thread and releases the serial port cleanly.
    pub fn disconnect(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.rx = None;
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }

    /// Drains all pending events from the background thread without blocking.
    pub fn poll_events(&mut self) -> Vec<SerialEvent> {
        let mut events = Vec::new();
        let Some(rx_mutex) = &self.rx else {
            return events;
        };

        if let Ok(rx) = rx_mutex.lock() {
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
        }
        events
    }
}

impl Default for SerialManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SerialManager {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn sleep_interruptible(duration: Duration, stop_flag: &AtomicBool) {
    let deadline = Instant::now() + duration;
    while !stop_flag.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let step = (deadline - now).min(Duration::from_millis(25));
        thread::sleep(step);
    }
}

fn run_auto_discovery_loop(
    enumerator: PortEnumerator,
    config: DiscoveryConfig,
    stop_flag: Arc<AtomicBool>,
    tx: mpsc::Sender<SerialEvent>,
) {
    let mut rejected_until: HashMap<String, Instant> = HashMap::new();
    let mut known_device_a: HashSet<String> = HashSet::new();
    let mut last_ports: Option<Vec<PortInfo>> = None;

    let _ = tx.send(SerialEvent::Searching);

    while !stop_flag.load(Ordering::Relaxed) {
        let ports = match (enumerator)() {
            Ok(ports) => ports,
            Err(err) => {
                let _ = tx.send(SerialEvent::Error(err));
                sleep_interruptible(config.scan_interval, &stop_flag);
                continue;
            }
        };

        if last_ports.as_ref() != Some(&ports) {
            let _ = tx.send(SerialEvent::PortsUpdated(ports.clone()));
            last_ports = Some(ports.clone());
        }

        // Clear cooldown/Device-A entries for ports that were unplugged so re-plugging probes immediately.
        rejected_until.retain(|name, _| ports.iter().any(|p| &p.name == name));
        known_device_a.retain(|name| ports.iter().any(|p| &p.name == name));

        let now = Instant::now();
        let mut connected_once = false;
        let mut silent_ports: Vec<String> = Vec::new();

        for port_info in ports.iter().filter(|p| p.is_usb) {
            if stop_flag.load(Ordering::Relaxed) {
                return;
            }
            if known_device_a.contains(&port_info.name) {
                continue;
            }
            if let Some(&until) = rejected_until.get(&port_info.name) {
                if now < until {
                    continue;
                }
            }

            let _ = tx.send(SerialEvent::PortDetected {
                port: port_info.name.clone(),
            });

            match probe_and_stream_port(&port_info.name, &config, &stop_flag, &tx, true) {
                ProbeOutcome::StreamEnded => {
                    connected_once = true;
                    rejected_until.remove(&port_info.name);
                    if !stop_flag.load(Ordering::Relaxed) {
                        let _ = tx.send(SerialEvent::Searching);
                    }
                    break;
                }
                ProbeOutcome::DeviceA => {
                    known_device_a.insert(port_info.name.clone());
                    let _ = tx.send(SerialEvent::VerificationRejected {
                        port: port_info.name.clone(),
                        reason: "Detected Device A (LoRa transmitter); waiting for Device B (receiver)."
                            .to_string(),
                    });
                    if !stop_flag.load(Ordering::Relaxed) {
                        let _ = tx.send(SerialEvent::Searching);
                    }
                }
                ProbeOutcome::Silent => {
                    silent_ports.push(port_info.name.clone());
                }
                ProbeOutcome::Rejected(reason) => {
                    rejected_until
                        .insert(port_info.name.clone(), Instant::now() + config.reject_cooldown);
                    let _ = tx.send(SerialEvent::VerificationRejected {
                        port: port_info.name.clone(),
                        reason,
                    });
                    if !stop_flag.load(Ordering::Relaxed) {
                        let _ = tx.send(SerialEvent::Searching);
                    }
                }
                ProbeOutcome::Stopped => return,
            }
        }

        if connected_once {
            continue;
        }

        // If one or more USB ports stayed completely silent (e.g. an already-booted Device B whose
        // board did not reset on RTS and is waiting for its 30s HB| or next LoRa EVENT|), keep
        // listening on all silent USB ports simultaneously so we never miss an emergency packet.
        if !silent_ports.is_empty() && !stop_flag.load(Ordering::Relaxed) {
            match passive_listen_silent_ports(
                &silent_ports,
                &enumerator,
                &config,
                &stop_flag,
                &tx,
                &mut known_device_a,
                &mut rejected_until,
                &mut last_ports,
            ) {
                PassiveOutcome::StreamEnded => {
                    if !stop_flag.load(Ordering::Relaxed) {
                        let _ = tx.send(SerialEvent::Searching);
                    }
                    continue;
                }
                PassiveOutcome::Stopped => return,
                PassiveOutcome::NewPortAppeared => continue,
                PassiveOutcome::Done => {}
            }
        }

        if !stop_flag.load(Ordering::Relaxed) {
            let _ = tx.send(SerialEvent::Searching);
            sleep_interruptible(config.scan_interval, &stop_flag);
        }
    }
}

fn run_manual_session(
    port_name: String,
    config: DiscoveryConfig,
    stop_flag: Arc<AtomicBool>,
    tx: mpsc::Sender<SerialEvent>,
) {
    let _ = tx.send(SerialEvent::PortDetected {
        port: port_name.clone(),
    });
    match probe_and_stream_port(&port_name, &config, &stop_flag, &tx, false) {
        ProbeOutcome::StreamEnded | ProbeOutcome::Stopped => {}
        ProbeOutcome::DeviceA => {
            let _ = tx.send(SerialEvent::Error(format!(
                "{port_name} is Device A (emergency transmitter), not Device B (rescue receiver). Select Device B's USB port."
            )));
        }
        ProbeOutcome::Silent => {
            let _ = tx.send(SerialEvent::Error(format!(
                "{port_name} stayed silent with no Device B output (expected Device B boot banner, HB|, EVENT|, or HELLO|)."
            )));
        }
        ProbeOutcome::Rejected(reason) => {
            let _ = tx.send(SerialEvent::Error(reason));
        }
    }
}

enum ProbeOutcome {
    StreamEnded,
    DeviceA,
    Silent,
    Rejected(String),
    Stopped,
}

enum PassiveOutcome {
    StreamEnded,
    NewPortAppeared,
    Done,
    Stopped,
}

fn open_serial_port(port_name: &str, baud_rate: u32, timeout: Duration) -> Result<Box<dyn SerialPort>, String> {
    let mut port = serialport::new(port_name, baud_rate)
        .timeout(timeout)
        .open()
        .map_err(|err| {
            let lower = err.to_string().to_ascii_lowercase();
            if lower.contains("busy") {
                format!(
                    "{port_name} is busy — close espflash or any other serial monitor using this port."
                )
            } else if err.kind() == serialport::ErrorKind::Io(ErrorKind::PermissionDenied) {
                format!(
                    "Permission denied opening {port_name} (check serial port permissions / dialout group): {err}"
                )
            } else {
                format!("Could not open {port_name} at {baud_rate} baud: {err}")
            }
        })?;

    // Release RTS first, then DTR so ESP32 stays in normal run mode (EN=HIGH, IO0=HIGH) without
    // accidentally entering UART download mode. Errors are ignored (e.g. virtual PTYs).
    let _ = port.write_request_to_send(false);
    let _ = port.write_data_terminal_ready(false);
    Ok(port)
}

/// Triggers a clean normal-boot hardware reset on standard ESP32 DevKit auto-reset circuits
/// (DTR=false, RTS=true -> EN=LOW, IO0=HIGH; then RTS=false -> EN=HIGH, IO0=HIGH).
fn pulse_esp32_normal_reset(port: &mut dyn SerialPort, stop_flag: &AtomicBool) {
    let _ = port.write_data_terminal_ready(false);
    let _ = port.write_request_to_send(true);
    sleep_interruptible(ESP_RESET_PULSE, stop_flag);
    let _ = port.write_request_to_send(false);
}

fn probe_and_stream_port(
    port_name: &str,
    config: &DiscoveryConfig,
    stop_flag: &AtomicBool,
    tx: &mpsc::Sender<SerialEvent>,
    will_retry_on_disconnect: bool,
) -> ProbeOutcome {
    let mut port = match open_serial_port(port_name, config.baud_rate, READ_TIMEOUT) {
        Ok(port) => port,
        Err(err) => return ProbeOutcome::Rejected(err),
    };

    let _ = tx.send(SerialEvent::Verifying {
        port: port_name.to_string(),
    });

    // Send initial dashboard handshake request (supported by HELLO-capable firmware & tests;
    // safely ignored by real Device B firmware which only transmits on UART).
    let _ = port.write_all(DASHBOARD_HANDSHAKE_LINE.as_bytes());
    let _ = port.flush();

    let verify_start = Instant::now();
    let mut retried_probe = false;
    let mut saw_any_bytes = false;
    let mut saw_non_empty_line = false;
    let mut read_buf = [0u8; 256];
    let mut line_buf: Vec<u8> = Vec::with_capacity(256);
    let mut verified_identity: Option<DeviceBIdentity> = None;
    let mut buffered_post_hello_lines: Vec<String> = Vec::new();

    // On manual connect, if the port stays silent (e.g. already-booted Device B without RTS reset),
    // wait up to `passive_listen_timeout` (35s) to catch HB| or an incoming EVENT|.
    let max_wait = if will_retry_on_disconnect {
        config.verify_timeout
    } else {
        config.verify_timeout.max(config.passive_listen_timeout)
    };

    while !stop_flag.load(Ordering::Relaxed) {
        let elapsed = verify_start.elapsed();
        if saw_non_empty_line && elapsed >= config.verify_timeout {
            break;
        }
        if elapsed >= max_wait {
            break;
        }

        if !retried_probe && elapsed >= config.probe_retry_delay {
            retried_probe = true;
            let _ = port.write_all(DASHBOARD_HANDSHAKE_LINE.as_bytes());
            let _ = port.flush();

            if config.reset_on_probe && !saw_any_bytes {
                pulse_esp32_normal_reset(port.as_mut(), stop_flag);
                if stop_flag.load(Ordering::Relaxed) {
                    return ProbeOutcome::Stopped;
                }
            }
        }

        match port.read(&mut read_buf) {
            Ok(0) => {
                return ProbeOutcome::Rejected(format!(
                    "{port_name} closed before Device B identity verification completed."
                ));
            }
            Ok(count) => {
                saw_any_bytes = true;
                for &byte in &read_buf[..count] {
                    if byte == b'\n' {
                        let line = String::from_utf8_lossy(&line_buf).into_owned();
                        line_buf.clear();
                        if !line.trim().is_empty() {
                            saw_non_empty_line = true;
                        }
                        if verified_identity.is_some() {
                            buffered_post_hello_lines.push(line);
                        } else if is_device_a_signature(&line) {
                            return ProbeOutcome::DeviceA;
                        } else if let Some((identity, forward)) = infer_device_b_identity(&line) {
                            verified_identity = Some(identity);
                            if forward {
                                buffered_post_hello_lines.push(line);
                            }
                        }
                    } else if line_buf.len() < MAX_LINE_BYTES {
                        line_buf.push(byte);
                    }
                }
                if verified_identity.is_some() {
                    break;
                }
            }
            Err(err)
                if err.kind() == ErrorKind::TimedOut || err.kind() == ErrorKind::Interrupted =>
            {
                continue;
            }
            Err(err) => {
                return ProbeOutcome::Rejected(format!(
                    "Serial read error while verifying {port_name}: {err}"
                ));
            }
        }
    }

    if stop_flag.load(Ordering::Relaxed) {
        return ProbeOutcome::Stopped;
    }

    let Some(identity) = verified_identity else {
        if !saw_non_empty_line {
            return ProbeOutcome::Silent;
        }
        return ProbeOutcome::Rejected(format!(
            "{port_name} did not identify as Device B (expected Device B banner, EVENT|, HB|, or HELLO|RESCUE_LINK|DEVICE_B|<ver>)."
        ));
    };

    stream_verified_port(
        port,
        port_name,
        config.baud_rate,
        identity,
        buffered_post_hello_lines,
        line_buf,
        stop_flag,
        tx,
        will_retry_on_disconnect,
    )
}

#[allow(clippy::too_many_arguments)]
fn stream_verified_port(
    mut port: Box<dyn SerialPort>,
    port_name: &str,
    baud_rate: u32,
    identity: DeviceBIdentity,
    buffered_lines: Vec<String>,
    mut line_buf: Vec<u8>,
    stop_flag: &AtomicBool,
    tx: &mpsc::Sender<SerialEvent>,
    will_retry_on_disconnect: bool,
) -> ProbeOutcome {
    let _ = port.set_timeout(READ_TIMEOUT);

    let _ = tx.send(SerialEvent::Connecting {
        port: port_name.to_string(),
    });
    let _ = tx.send(SerialEvent::VerifiedConnected {
        port: port_name.to_string(),
        baud_rate,
        identity,
    });

    // Forward any lines that triggered verification or arrived in the same read burst
    for line in buffered_lines {
        if tx.send(SerialEvent::LineReceived(line)).is_err() {
            return ProbeOutcome::Stopped;
        }
    }

    let mut read_buf = [0u8; 256];
    // Continuous verified reader loop
    while !stop_flag.load(Ordering::Relaxed) {
        match port.read(&mut read_buf) {
            Ok(0) => {
                let _ = tx.send(SerialEvent::Disconnected {
                    reason: Some(format!("Device B disconnected ({port_name} closed).")),
                    will_retry: will_retry_on_disconnect,
                });
                return ProbeOutcome::StreamEnded;
            }
            Ok(count) => {
                for &byte in &read_buf[..count] {
                    if byte == b'\n' {
                        let line = String::from_utf8_lossy(&line_buf).into_owned();
                        line_buf.clear();
                        if tx.send(SerialEvent::LineReceived(line)).is_err() {
                            return ProbeOutcome::Stopped;
                        }
                    } else if line_buf.len() < MAX_LINE_BYTES {
                        line_buf.push(byte);
                    }
                }
            }
            Err(err)
                if err.kind() == ErrorKind::TimedOut || err.kind() == ErrorKind::Interrupted =>
            {
                continue;
            }
            Err(err) => {
                if !stop_flag.load(Ordering::Relaxed) {
                    let _ = tx.send(SerialEvent::Disconnected {
                        reason: Some(format!("Device B USB connection lost: {err}")),
                        will_retry: will_retry_on_disconnect,
                    });
                }
                return ProbeOutcome::StreamEnded;
            }
        }
    }

    let _ = tx.send(SerialEvent::Disconnected {
        reason: None,
        will_retry: false,
    });
    ProbeOutcome::Stopped
}

struct SilentCandidate {
    name: String,
    port: Box<dyn SerialPort>,
    line_buf: Vec<u8>,
    first_noise_at: Option<Instant>,
}

#[allow(clippy::too_many_arguments)]
fn passive_listen_silent_ports(
    silent_port_names: &[String],
    enumerator: &PortEnumerator,
    config: &DiscoveryConfig,
    stop_flag: &AtomicBool,
    tx: &mpsc::Sender<SerialEvent>,
    known_device_a: &mut HashSet<String>,
    rejected_until: &mut HashMap<String, Instant>,
    last_ports: &mut Option<Vec<PortInfo>>,
) -> PassiveOutcome {
    let mut candidates: Vec<SilentCandidate> = Vec::new();
    for name in silent_port_names {
        if let Ok(port) = open_serial_port(name, config.baud_rate, PASSIVE_READ_TIMEOUT) {
            candidates.push(SilentCandidate {
                name: name.clone(),
                port,
                line_buf: Vec::with_capacity(256),
                first_noise_at: None,
            });
        }
    }

    if candidates.is_empty() {
        return PassiveOutcome::Done;
    }

    let _ = tx.send(SerialEvent::Verifying {
        port: candidates[0].name.clone(),
    });

    let listen_start = Instant::now();
    let mut last_enum_check = Instant::now();
    let mut read_buf = [0u8; 256];

    while !stop_flag.load(Ordering::Relaxed)
        && !candidates.is_empty()
        && listen_start.elapsed() < config.passive_listen_timeout
    {
        if last_enum_check.elapsed() >= config.scan_interval {
            last_enum_check = Instant::now();
            if let Ok(ports) = (enumerator)() {
                if last_ports.as_ref() != Some(&ports) {
                    let _ = tx.send(SerialEvent::PortsUpdated(ports.clone()));
                    *last_ports = Some(ports.clone());
                }
                let has_new_usb_port = ports.iter().any(|p| {
                    p.is_usb
                        && !known_device_a.contains(&p.name)
                        && !candidates.iter().any(|c| c.name == p.name)
                        && rejected_until
                            .get(&p.name)
                            .is_none_or(|&until| Instant::now() >= until)
                });
                if has_new_usb_port {
                    return PassiveOutcome::NewPortAppeared;
                }
            }
        }

        let mut winner: Option<(usize, DeviceBIdentity, Vec<String>)> = None;
        let mut to_remove: Vec<(usize, Option<String>, bool)> = Vec::new();

        for (idx, cand) in candidates.iter_mut().enumerate() {
            if stop_flag.load(Ordering::Relaxed) {
                return PassiveOutcome::Stopped;
            }
            match cand.port.read(&mut read_buf) {
                Ok(0) => {
                    to_remove.push((idx, None, false));
                }
                Ok(count) => {
                    let mut verified: Option<DeviceBIdentity> = None;
                    let mut buffered: Vec<String> = Vec::new();
                    let mut is_dev_a = false;

                    for &byte in &read_buf[..count] {
                        if byte == b'\n' {
                            let line = String::from_utf8_lossy(&cand.line_buf).into_owned();
                            cand.line_buf.clear();
                            if verified.is_some() {
                                buffered.push(line);
                            } else if is_device_a_signature(&line) {
                                is_dev_a = true;
                                break;
                            } else if let Some((id, forward)) = infer_device_b_identity(&line) {
                                verified = Some(id);
                                if forward {
                                    buffered.push(line);
                                }
                            } else if !line.trim().is_empty() && cand.first_noise_at.is_none() {
                                cand.first_noise_at = Some(Instant::now());
                            }
                        } else if cand.line_buf.len() < MAX_LINE_BYTES {
                            cand.line_buf.push(byte);
                        }
                    }

                    if let Some(identity) = verified {
                        winner = Some((idx, identity, buffered));
                        break;
                    } else if is_dev_a {
                        to_remove.push((
                            idx,
                            Some(
                                "Detected Device A (LoRa transmitter); waiting for Device B (receiver)."
                                    .to_string(),
                            ),
                            true,
                        ));
                    } else if cand
                        .first_noise_at
                        .is_some_and(|t| t.elapsed() >= config.verify_timeout)
                    {
                        to_remove.push((
                            idx,
                            Some(format!(
                                "{} did not identify as Device B.",
                                cand.name
                            )),
                            false,
                        ));
                    }
                }
                Err(err)
                    if err.kind() == ErrorKind::TimedOut || err.kind() == ErrorKind::Interrupted =>
                {
                    if cand
                        .first_noise_at
                        .is_some_and(|t| t.elapsed() >= config.verify_timeout)
                    {
                        to_remove.push((
                            idx,
                            Some(format!("{} did not identify as Device B.", cand.name)),
                            false,
                        ));
                    }
                }
                Err(_) => {
                    to_remove.push((idx, None, false));
                }
            }
        }

        if let Some((win_idx, identity, buffered)) = winner {
            let win = candidates.swap_remove(win_idx);
            // Release all other silent ports before streaming from Device B
            drop(candidates);
            return match stream_verified_port(
                win.port,
                &win.name,
                config.baud_rate,
                identity,
                buffered,
                win.line_buf,
                stop_flag,
                tx,
                true,
            ) {
                ProbeOutcome::Stopped => PassiveOutcome::Stopped,
                _ => PassiveOutcome::StreamEnded,
            };
        }

        for (idx, reason, is_dev_a) in to_remove.into_iter().rev() {
            let removed = candidates.remove(idx);
            if is_dev_a {
                known_device_a.insert(removed.name.clone());
            } else if reason.is_some() {
                rejected_until
                    .insert(removed.name.clone(), Instant::now() + config.reject_cooldown);
            }
            if let Some(reason) = reason {
                let _ = tx.send(SerialEvent::VerificationRejected {
                    port: removed.name,
                    reason,
                });
            }
        }
    }

    if stop_flag.load(Ordering::Relaxed) {
        PassiveOutcome::Stopped
    } else {
        PassiveOutcome::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast_test_config() -> DiscoveryConfig {
        DiscoveryConfig {
            baud_rate: DEFAULT_BAUD_RATE,
            scan_interval: Duration::from_millis(35),
            verify_timeout: Duration::from_millis(300),
            probe_retry_delay: Duration::from_millis(75),
            reject_cooldown: Duration::from_millis(350),
            reset_on_probe: false,
            passive_listen_timeout: Duration::from_millis(900),
        }
    }

    #[test]
    fn serial_port_enumeration_succeeds() {
        let result = list_ports();
        assert!(result.is_ok(), "list_ports failed: {result:?}");
    }

    #[test]
    fn connecting_to_missing_port_reports_error_and_disconnects_cleanly() {
        let mut manager =
            SerialManager::with_enumerator(Arc::new(list_ports), fast_test_config());
        manager.connect_manual(
            "/dev/rescue-link-nonexistent-port".to_string(),
            DEFAULT_BAUD_RATE,
        );

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut saw_error = false;
        while Instant::now() < deadline {
            for event in manager.poll_events() {
                if matches!(event, SerialEvent::Error(_)) {
                    saw_error = true;
                }
            }
            if saw_error {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }

        assert!(saw_error, "expected SerialEvent::Error for nonexistent port");
        manager.disconnect();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_invalid_usb_device_and_auto_connects_when_device_b_arrives() {
        use serialport::SerialPort;

        let mock_ports: Arc<Mutex<Vec<PortInfo>>> = Arc::new(Mutex::new(Vec::new()));
        let enum_ports = Arc::clone(&mock_ports);
        let enumerator: PortEnumerator = Arc::new(move || Ok(enum_ports.lock().unwrap().clone()));

        let mut manager = SerialManager::with_enumerator(enumerator, fast_test_config());
        manager.start_auto_discovery();

        // 1. Starts searching before any USB device is connected
        let mut saw_searching = false;
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline && !saw_searching {
            for ev in manager.poll_events() {
                if matches!(ev, SerialEvent::Searching) {
                    saw_searching = true;
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(saw_searching, "expected initial Searching state");

        // 2. Connect an invalid USB device (prints random noise, never sends HELLO|RESCUE_LINK|DEVICE_B)
        let (mut bad_master, bad_slave) = serialport::TTYPort::pair().expect("bad PTY");
        let bad_name = bad_slave.name().expect("bad PTY name");
        let bad_writer = thread::spawn(move || {
            let _ = bad_master.write_all(b"SOME_OTHER_DEVICE_BOOT_LOG\n");
            let _ = bad_master.flush();
            thread::sleep(Duration::from_millis(450));
            drop(bad_master);
        });
        mock_ports.lock().unwrap().push(PortInfo {
            name: bad_name.clone(),
            label: format!("{bad_name} (Invalid USB Device)"),
            is_usb: true,
        });

        let mut saw_rejected = false;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && !saw_rejected {
            for ev in manager.poll_events() {
                if let SerialEvent::VerificationRejected { ref port, .. } = ev {
                    if port == &bad_name {
                        saw_rejected = true;
                    }
                }
                assert!(
                    !matches!(ev, SerialEvent::VerifiedConnected { .. }),
                    "invalid USB device must never be marked verified connected"
                );
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(saw_rejected, "expected VerificationRejected for invalid USB device");
        let _ = bad_writer.join();
        drop(bad_slave);

        // 3. Plug in genuine Device B responder after startup
        let (mut dev_b_master, dev_b_slave) = serialport::TTYPort::pair().expect("dev B PTY");
        let dev_b_name = dev_b_slave.name().expect("dev B PTY name");
        dev_b_master
            .set_timeout(Duration::from_millis(100))
            .unwrap();

        let dev_b_sim = thread::spawn(move || {
            let mut buf = [0u8; 128];
            let mut acc = String::new();
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if let Ok(n) = dev_b_master.read(&mut buf) {
                    acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if acc.contains("HOST|RESCUE_LINK|DASHBOARD|1") {
                        dev_b_master
                            .write_all(
                                b"HELLO|RESCUE_LINK|DEVICE_B|1|0.1.0\n\
                                  STATUS|DEVICE_B|READY|SX1278 433MHz\n\
                                  REQ|NODE01|9F3A12C4-0001|SOS|-65\n",
                            )
                            .unwrap();
                        dev_b_master.flush().unwrap();
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_millis(300));
            // Simulate abrupt USB unplug
            drop(dev_b_master);
        });

        *mock_ports.lock().unwrap() = vec![PortInfo {
            name: dev_b_name.clone(),
            label: format!("{dev_b_name} (ESP32 Device B)"),
            is_usb: true,
        }];

        let mut verified_fw = None;
        let mut received_lines = Vec::new();
        let mut saw_disconnect_retry = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline
            && (verified_fw.is_none() || received_lines.len() < 2 || !saw_disconnect_retry)
        {
            for ev in manager.poll_events() {
                match ev {
                    SerialEvent::VerifiedConnected { port, identity, .. } => {
                        assert_eq!(port, dev_b_name);
                        verified_fw = identity.firmware_version;
                    }
                    SerialEvent::LineReceived(line) => received_lines.push(line),
                    SerialEvent::Disconnected { will_retry, .. } => {
                        if will_retry {
                            saw_disconnect_retry = true;
                        }
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(15));
        }

        let _ = dev_b_sim.join();
        drop(dev_b_slave);
        assert_eq!(verified_fw.as_deref(), Some("0.1.0"));
        assert!(
            received_lines
                .iter()
                .any(|l| l.contains("STATUS|DEVICE_B|READY")),
            "expected READY line after handshake, got {received_lines:?}"
        );
        assert!(
            received_lines
                .iter()
                .any(|l| l.contains("REQ|NODE01|9F3A12C4-0001|SOS|-65")),
            "expected REQ line after handshake, got {received_lines:?}"
        );
        assert!(
            saw_disconnect_retry,
            "expected Disconnected with will_retry=true after USB unplug"
        );

        manager.disconnect();
    }
}
