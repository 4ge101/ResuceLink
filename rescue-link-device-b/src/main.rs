//! RESCUE-LINK Device B: rescue station / receiver (ESP32 + Ra-02 SX1278).
//!
//! 1. Receives `REQ|<device>|<request id>|<SOS|MEDICAL>` over LoRa.
//! 2. Validates the packet, then sends `ACK|<device>|<request id>` over LoRa.
//!    Duplicates (retries from Device A) are ACKed again but flagged.
//! 3. Forwards each request to the laptop over USB serial (115200 baud) as a
//!    machine-readable line:
//!
//!      EVENT|<device>|<request id>|<kind>|<rssi dBm>|<snr dB>|<dup 0/1>|<ack_sent 0/1>
//!
//!    e.g.  EVENT|NODE01|9F3A12C4-0007|SOS|-62|9.5|0|1
//!
//!    Other serial lines: "[...]" human-readable logs and "HB|<uptime s>|<unique requests>"
//!    heartbeats every 30 s. A dashboard should only parse lines that start with
//!    "EVENT|" or "HB|".
//!
//! Wiring is identical to Device A's Ra-02 wiring (no buttons or LEDs).

#[allow(dead_code)]
mod protocol;
#[allow(dead_code)]
mod radio;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{InputPin, OutputPin, PinDriver};
use esp_idf_hal::peripherals::Peripherals;
use esp_idf_hal::spi::config::Config as SpiConfig;
use esp_idf_hal::spi::{SpiDeviceDriver, SpiDriver, SpiDriverConfig};
use esp_idf_hal::units::Hertz;

use radio::{Radio, Received};

/// Wait before replying so Device A is certain to be back in receive mode.
const ACK_DELAY_MS: u32 = 100;
/// Main loop tick.
const LOOP_TICK_MS: u32 = 5;
/// Number of recent request IDs remembered for duplicate detection.
const RECENT_IDS: usize = 16;
/// Heartbeat interval on the serial port.
const HEARTBEAT_EVERY: Duration = Duration::from_secs(30);
/// After this many consecutive radio errors the radio is re-initialised.
const MAX_CONSECUTIVE_ERRORS: u32 = 10;

fn halt(msg: &str) -> ! {
    loop {
        println!("[FATAL] {msg}");
        FreeRtos::delay_ms(5000);
    }
}

fn recover_radio(radio: &mut Radio) -> bool {
    println!("[RADIO] too many errors, re-initialising radio...");
    match radio.init() {
        Ok(()) => match radio.start_receive() {
            Ok(()) => {
                println!("[RADIO] recovered, listening");
                true
            }
            Err(e) => {
                println!("[RADIO] recovery failed (RX): {e:#}");
                false
            }
        },
        Err(e) => {
            println!("[RADIO] recovery failed (init): {e:#}");
            false
        }
    }
}

/// Handles one received packet. Returns true if it was a new (non-duplicate) request.
fn handle_packet(radio: &mut Radio, rx: &Received, recent: &mut VecDeque<String>) -> bool {
    let parsed = protocol::parse_request(&rx.data)
        .map(|(device, id, kind)| (device.to_string(), id.to_string(), kind));

    let Some((device, id, kind)) = parsed else {
        println!(
            "[RX] ignored invalid packet: {:?} (RSSI {} dBm)",
            String::from_utf8_lossy(&rx.data),
            rx.rssi_dbm
        );
        return false;
    };

    let duplicate = recent.iter().any(|known| known == &id);
    if !duplicate {
        if recent.len() >= RECENT_IDS {
            recent.pop_front();
        }
        recent.push_back(id.clone());
    }

    println!(
        "[REQ] {} from {} id {}{} (RSSI {} dBm, SNR {:.1} dB)",
        kind.as_str(),
        device,
        id,
        if duplicate { " [duplicate retry]" } else { "" },
        rx.rssi_dbm,
        rx.snr_db
    );

    // Always ACK, even duplicates: Device A may have missed our previous ACK.
    FreeRtos::delay_ms(ACK_DELAY_MS);
    let ack = protocol::encode_ack(&device, &id);
    let ack_sent = match radio.transmit(ack.as_bytes()) {
        Ok(()) => {
            println!("[ACK] sent: {ack}");
            true
        }
        Err(e) => {
            println!("[ACK] send ERROR: {e:#}");
            false
        }
    };

    // Machine-readable line for the laptop dashboard.
    println!(
        "EVENT|{}|{}|{}|{}|{:.1}|{}|{}",
        device,
        id,
        kind.as_str(),
        rx.rssi_dbm,
        rx.snr_db,
        if duplicate { 1 } else { 0 },
        if ack_sent { 1 } else { 0 }
    );

    !duplicate
}

fn main() -> anyhow::Result<()> {
    esp_idf_sys::link_patches();
    FreeRtos::delay_ms(300);

    println!();
    println!("=== RESCUE-LINK Device B (rescue station) ===");
    println!("Firmware {}", env!("CARGO_PKG_VERSION"));

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // LoRa on VSPI: SCK 18, MOSI 23, MISO 19, NSS 5, RST 14, DIO0 26
    let spi_driver = SpiDriver::new(
        peripherals.spi3,
        pins.gpio18,
        pins.gpio23,
        Some(pins.gpio19),
        &SpiDriverConfig::new(),
    )?;
    let spi = SpiDeviceDriver::new(
        spi_driver,
        Some(pins.gpio5),
        &SpiConfig::new().baudrate(Hertz(1_000_000)),
    )?;
    let reset = PinDriver::output(pins.gpio14.downgrade_output())?;
    let dio0 = PinDriver::input(pins.gpio26.downgrade_input())?;
    let mut radio = Radio::new(spi, reset, dio0);

    println!(
        "[RADIO] freq {:.3} MHz | SF{} | BW {} Hz | CR 4/{} | sync 0x{:02X} | TX {} dBm",
        radio::LORA_FREQUENCY_HZ as f64 / 1e6,
        radio::SPREADING_FACTOR,
        radio::BANDWIDTH_HZ,
        radio::CODING_RATE_DENOM,
        radio::SYNC_WORD,
        radio::TX_POWER_DBM
    );

    if let Err(e) = radio.init() {
        halt(&format!("radio init failed: {e:#}"));
    }
    if let Err(e) = radio.start_receive() {
        halt(&format!("cannot enter RX mode: {e:#}"));
    }
    println!("[RADIO] SX1278 initialised OK, listening for requests");

    let boot = Instant::now();
    let mut last_heartbeat = Instant::now();
    let mut recent: VecDeque<String> = VecDeque::with_capacity(RECENT_IDS);
    let mut unique_requests: u32 = 0;
    let mut consecutive_errors: u32 = 0;

    loop {
        match radio.poll_receive() {
            Ok(Some(rx)) => {
                consecutive_errors = 0;
                if handle_packet(&mut radio, &rx, &mut recent) {
                    unique_requests = unique_requests.wrapping_add(1);
                }
            }
            Ok(None) => {
                consecutive_errors = 0;
            }
            Err(e) => {
                consecutive_errors += 1;
                println!("[RX] ERROR ({consecutive_errors}): {e:#}");
                if consecutive_errors >= MAX_CONSECUTIVE_ERRORS {
                    if recover_radio(&mut radio) {
                        consecutive_errors = 0;
                    } else {
                        consecutive_errors = MAX_CONSECUTIVE_ERRORS / 2;
                        FreeRtos::delay_ms(1000);
                    }
                }
            }
        }

        if last_heartbeat.elapsed() >= HEARTBEAT_EVERY {
            println!("HB|{}|{}", boot.elapsed().as_secs(), unique_requests);
            last_heartbeat = Instant::now();
        }

        FreeRtos::delay_ms(LOOP_TICK_MS);
    }
}
