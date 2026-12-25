//! RESCUE-LINK Device A: emergency transmitter (ESP32 + Ra-02 SX1278).

mod buttons;
mod leds;
mod protocol;
mod radio;

use std::time::{Duration, Instant};

use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{IOPin, InputPin, OutputPin, PinDriver};
use esp_idf_hal::peripherals::Peripherals;
use esp_idf_hal::spi::config::Config as SpiConfig;
use esp_idf_hal::spi::{SpiDeviceDriver, SpiDriver, SpiDriverConfig};
use esp_idf_hal::units::Hertz;

use buttons::Buttons;
use leds::{Leds, RedMode};
use protocol::{EmergencyKind, RequestIdGenerator};
use radio::Radio;

/// Prints "[DBG] SOS pressed=.. MEDICAL pressed=.." whenever a button pin
/// changes state. Useful to verify wiring. Set to false for normal use.
const DEBUG_BUTTON_LEVELS: bool = true;

/// Total transmissions per emergency event (1 initial + 2 retries).
const MAX_SEND_ATTEMPTS: u8 = 3;
/// How long to wait for the ACK after each transmission.
const ACK_TIMEOUT: Duration = Duration::from_millis(3000);
/// Main loop tick.
const LOOP_TICK_MS: u32 = 5;
/// Red LED blink half-period while sending / waiting.
const SENDING_BLINK: Duration = Duration::from_millis(250);
/// Green LED on-time after a matching ACK.
const GREEN_HOLD: Duration = Duration::from_millis(1500);
/// Pause after a failed transmit() call before the next attempt.
const TX_ERROR_PAUSE: Duration = Duration::from_millis(500);

enum Outcome {
    Acked,
    Failed,
}

fn printable(bytes: &[u8]) -> String {
    format!("{:?}", String::from_utf8_lossy(bytes))
}

/// Keeps LEDs running and discards button presses (duplicate suppression).
fn service(leds: &mut Leds, buttons: &mut Buttons, duration: Duration) {
    let end = Instant::now() + duration;
    while Instant::now() < end {
        leds.update();
        discard_buttons(buttons);
        FreeRtos::delay_ms(LOOP_TICK_MS);
    }
}

fn discard_buttons(buttons: &mut Buttons) {
    if let Some(kind) = buttons.poll() {
        println!("[BTN] {} press ignored: request in progress", kind.as_str());
    }
}

fn process_request(
    radio: &mut Radio,
    buttons: &mut Buttons,
    leds: &mut Leds,
    request_id: &str,
    kind: EmergencyKind,
) -> Outcome {
    let packet = protocol::encode_request(request_id, kind);
    leds.set_red_mode(RedMode::Blink(SENDING_BLINK));

    for attempt in 1..=MAX_SEND_ATTEMPTS {
        println!("[TX] attempt {}/{}: {}", attempt, MAX_SEND_ATTEMPTS, packet);
        if let Err(e) = radio.transmit(packet.as_bytes()) {
            println!("[TX] ERROR: {e:#}");
            service(leds, buttons, TX_ERROR_PAUSE);
            continue;
        }
        println!("[TX] sent, waiting for ACK ({} ms)...", ACK_TIMEOUT.as_millis());

        let deadline = Instant::now() + ACK_TIMEOUT;
        while Instant::now() < deadline {
            leds.update();
            discard_buttons(buttons);
            match radio.poll_receive() {
                Ok(Some(rx)) => {
                    if protocol::is_ack_for(&rx.data, request_id) {
                        println!(
                            "[ACK] matching ACK received: {} (RSSI {} dBm, SNR {:.1} dB)",
                            printable(&rx.data),
                            rx.rssi_dbm,
                            rx.snr_db
                        );
                        return Outcome::Acked;
                    }
                    println!("[RX] ignored non-matching packet: {}", printable(&rx.data));
                }
                Ok(None) => {}
                Err(e) => println!("[RX] ERROR: {e:#}"),
            }
            FreeRtos::delay_ms(LOOP_TICK_MS);
        }
        println!("[ACK] timeout on attempt {}", attempt);
    }
    Outcome::Failed
}

/// Unrecoverable error: fast red blink forever, message repeated on serial.
fn halt_with_error(leds: &mut Leds, msg: &str) -> ! {
    leds.set_red_mode(RedMode::Blink(Duration::from_millis(100)));
    let mut last_print = Instant::now();
    println!("[FATAL] {msg}");
    loop {
        leds.update();
        if last_print.elapsed() >= Duration::from_secs(5) {
            println!("[FATAL] {msg}");
            last_print = Instant::now();
        }
        FreeRtos::delay_ms(10);
    }
}

fn main() -> anyhow::Result<()> {
    esp_idf_sys::link_patches();
    FreeRtos::delay_ms(300);

    println!();
    println!("=== RESCUE-LINK Device A (emergency transmitter) ===");
    println!("Firmware {} | device id {}", env!("CARGO_PKG_VERSION"), protocol::DEVICE_ID);

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // LEDs: red GPIO25, green GPIO27
    let mut leds = Leds::new(pins.gpio25.downgrade_output(), pins.gpio27.downgrade_output())?;
    // Buttons (active low, internal pull-up): SOS GPIO32, Medical GPIO33
    let mut buttons = Buttons::new(pins.gpio32.downgrade(), pins.gpio33.downgrade())?;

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
        halt_with_error(&mut leds, &format!("radio init failed: {e:#}"));
    }
    if let Err(e) = radio.start_receive() {
        halt_with_error(&mut leds, &format!("cannot enter RX mode: {e:#}"));
    }
    println!("[RADIO] SX1278 initialised OK, listening");

    let session = unsafe { esp_idf_sys::esp_random() };
    let mut ids = RequestIdGenerator::new(session);
    println!("[SYS] session {} | SOS=GPIO32 MEDICAL=GPIO33", ids.session_hex());
    if DEBUG_BUTTON_LEVELS {
        println!("[DBG] button level debug is ON (set DEBUG_BUTTON_LEVELS=false in main.rs to disable)");
    }
    println!("[SYS] idle, waiting for button press");

    let mut last_levels = buttons.raw_levels();
    if DEBUG_BUTTON_LEVELS {
        println!(
            "[DBG] initial: SOS pressed={} MEDICAL pressed={}",
            last_levels.0, last_levels.1
        );
    }

    loop {
        leds.update();

        if DEBUG_BUTTON_LEVELS {
            let levels = buttons.raw_levels();
            if levels != last_levels {
                println!("[DBG] SOS pressed={} MEDICAL pressed={}", levels.0, levels.1);
                last_levels = levels;
            }
        }

        if let Some(kind) = buttons.poll() {
            let request_id = ids.next_id();
            println!("[BTN] {} pressed -> request {}", kind.as_str(), request_id);

            match process_request(&mut radio, &mut buttons, &mut leds, &request_id, kind) {
                Outcome::Acked => {
                    // Only reachable after an exactly matching ACK.
                    leds.set_red_mode(RedMode::Off);
                    leds.pulse_green(GREEN_HOLD);
                    println!("[RESULT] DELIVERED: {} acknowledged", request_id);
                    service(&mut leds, &mut buttons, GREEN_HOLD);
                    println!("[SYS] idle");
                }
                Outcome::Failed => {
                    leds.set_red_mode(RedMode::Failure(Instant::now()));
                    println!(
                        "[RESULT] FAILED: no ACK for {} after {} attempts (red LED latched; press a button to retry)",
                        request_id, MAX_SEND_ATTEMPTS
                    );
                }
            }
            last_levels = buttons.raw_levels();
        } else {
            // Idle: drain and log unrelated packets so the FIFO never goes stale.
            match radio.poll_receive() {
                Ok(Some(rx)) => println!("[RX] idle, ignored packet: {}", printable(&rx.data)),
                Ok(None) => {}
                Err(e) => println!("[RX] ERROR: {e:#}"),
            }
        }

        FreeRtos::delay_ms(LOOP_TICK_MS);
    }
}