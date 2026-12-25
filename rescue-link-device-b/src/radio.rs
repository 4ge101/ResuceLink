//! Minimal SX1278 (Ra-02) LoRa driver over esp-idf-hal SPI.
//! Polling based (reads RegIrqFlags); DIO0 is wired and configured as input
//! but not required by this driver.

use anyhow::{bail, Result};
use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{AnyInputPin, AnyOutputPin, Input, Output, PinDriver};
use esp_idf_hal::spi::{SpiDeviceDriver, SpiDriver};
use std::time::{Duration, Instant};

// =====================================================================
//                    USER-CONFIGURABLE RADIO SETTINGS
//  Device A and Device B MUST use identical values for all of these
//  (except TX power, which may differ).
// =====================================================================

/// Carrier frequency in Hz. The Ra-02 SX1278 supports 410-525 MHz.
/// 433 MHz is only a PLACEHOLDER. Choose a frequency that is legal for your
/// use in Nepal (check with the Nepal Telecommunications Authority).
pub const LORA_FREQUENCY_HZ: u32 = 433_000_000;

/// Safety interlock. The radio refuses to start while this is `false`.
pub const FREQUENCY_CONFIRMED_LEGAL: bool = true;

/// Spreading factor 7..=12.
pub const SPREADING_FACTOR: u8 = 9;
/// Bandwidth in Hz: 7800, 10400, 15600, 20800, 31250, 41700, 62500,
/// 125000, 250000 or 500000.
pub const BANDWIDTH_HZ: u32 = 125_000;
/// Coding rate denominator: 5 => 4/5 ... 8 => 4/8.
pub const CODING_RATE_DENOM: u8 = 5;
/// Sync word (0x12 = private network).
pub const SYNC_WORD: u8 = 0x12;
/// Preamble length in symbols.
pub const PREAMBLE_LEN: u16 = 8;
/// TX power in dBm on PA_BOOST: 2..=17. Keep low; raise only within legal limits.
pub const TX_POWER_DBM: u8 = 10;

// =====================================================================

/// Largest payload this driver handles (single SPI transaction without DMA).
pub const MAX_PAYLOAD: usize = 60;
const TX_TIMEOUT: Duration = Duration::from_millis(5000);

const fn bandwidth_code(hz: u32) -> u8 {
    match hz {
        7_800 => 0,
        10_400 => 1,
        15_600 => 2,
        20_800 => 3,
        31_250 => 4,
        41_700 => 5,
        62_500 => 6,
        125_000 => 7,
        250_000 => 8,
        500_000 => 9,
        _ => 0xFF,
    }
}
const BW_CODE: u8 = bandwidth_code(BANDWIDTH_HZ);
/// Low-data-rate optimisation is required when symbol time > 16 ms.
const LOW_DATA_RATE_OPT: bool = ((1u32 << SPREADING_FACTOR) * 1000) > 16 * BANDWIDTH_HZ;

const _: () = assert!(
    LORA_FREQUENCY_HZ >= 410_000_000 && LORA_FREQUENCY_HZ <= 525_000_000,
    "LORA_FREQUENCY_HZ outside the Ra-02 SX1278 range (410-525 MHz)"
);
const _: () = assert!(SPREADING_FACTOR >= 7 && SPREADING_FACTOR <= 12, "SF must be 7..=12");
const _: () = assert!(BW_CODE != 0xFF, "unsupported BANDWIDTH_HZ");
const _: () = assert!(CODING_RATE_DENOM >= 5 && CODING_RATE_DENOM <= 8, "CR must be 5..=8");
const _: () = assert!(TX_POWER_DBM >= 2 && TX_POWER_DBM <= 17, "TX_POWER_DBM must be 2..=17");

// Registers
const REG_FIFO: u8 = 0x00;
const REG_OP_MODE: u8 = 0x01;
const REG_FRF_MSB: u8 = 0x06;
const REG_FRF_MID: u8 = 0x07;
const REG_FRF_LSB: u8 = 0x08;
const REG_PA_CONFIG: u8 = 0x09;
const REG_FIFO_ADDR_PTR: u8 = 0x0D;
const REG_FIFO_TX_BASE: u8 = 0x0E;
const REG_FIFO_RX_BASE: u8 = 0x0F;
const REG_FIFO_RX_CURRENT: u8 = 0x10;
const REG_IRQ_FLAGS: u8 = 0x12;
const REG_RX_NB_BYTES: u8 = 0x13;
const REG_PKT_SNR: u8 = 0x19;
const REG_PKT_RSSI: u8 = 0x1A;
const REG_MODEM_CONFIG1: u8 = 0x1D;
const REG_MODEM_CONFIG2: u8 = 0x1E;
const REG_PREAMBLE_MSB: u8 = 0x20;
const REG_PREAMBLE_LSB: u8 = 0x21;
const REG_PAYLOAD_LENGTH: u8 = 0x22;
const REG_MODEM_CONFIG3: u8 = 0x26;
const REG_DETECT_OPTIMIZE: u8 = 0x31;
const REG_DETECTION_THRESHOLD: u8 = 0x37;
const REG_SYNC_WORD: u8 = 0x39;
const REG_DIO_MAPPING1: u8 = 0x40;
const REG_VERSION: u8 = 0x42;

const LONG_RANGE: u8 = 0x80;
const MODE_SLEEP: u8 = 0x00;
const MODE_STDBY: u8 = 0x01;
const MODE_TX: u8 = 0x03;
const MODE_RX_CONT: u8 = 0x05;

const IRQ_TX_DONE: u8 = 0x08;
const IRQ_CRC_ERROR: u8 = 0x20;
const IRQ_RX_DONE: u8 = 0x40;

const EXPECTED_VERSION: u8 = 0x12;

/// A packet received over LoRa.
pub struct Received {
    pub data: Vec<u8>,
    pub rssi_dbm: i32,
    pub snr_db: f32,
}

pub struct Radio {
    spi: SpiDeviceDriver<'static, SpiDriver<'static>>,
    reset: PinDriver<'static, AnyOutputPin, Output>,
    _dio0: PinDriver<'static, AnyInputPin, Input>,
}

impl Radio {
    pub fn new(
        spi: SpiDeviceDriver<'static, SpiDriver<'static>>,
        reset: PinDriver<'static, AnyOutputPin, Output>,
        dio0: PinDriver<'static, AnyInputPin, Input>,
    ) -> Self {
        Self { spi, reset, _dio0: dio0 }
    }

    // ---------- low level SPI ----------

    fn read_reg(&mut self, reg: u8) -> Result<u8> {
        let mut buf = [reg & 0x7F, 0x00];
        self.spi.transfer_in_place(&mut buf)?;
        Ok(buf[1])
    }

    fn write_reg(&mut self, reg: u8, value: u8) -> Result<()> {
        self.spi.write(&[reg | 0x80, value])?;
        Ok(())
    }

    fn write_fifo(&mut self, data: &[u8]) -> Result<()> {
        let mut buf = Vec::with_capacity(data.len() + 1);
        buf.push(REG_FIFO | 0x80);
        buf.extend_from_slice(data);
        self.spi.write(&buf)?;
        Ok(())
    }

    fn read_fifo(&mut self, len: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; len + 1];
        buf[0] = REG_FIFO & 0x7F;
        self.spi.transfer_in_place(&mut buf)?;
        Ok(buf[1..].to_vec())
    }

    fn set_mode(&mut self, mode: u8) -> Result<()> {
        self.write_reg(REG_OP_MODE, LONG_RANGE | mode)
    }

    fn hard_reset(&mut self) {
        let _ = self.reset.set_low();
        FreeRtos::delay_ms(5);
        let _ = self.reset.set_high();
        FreeRtos::delay_ms(15);
    }

    // ---------- public API ----------

    /// Resets and configures the radio. Leaves it in standby.
    pub fn init(&mut self) -> Result<()> {
        if !FREQUENCY_CONFIRMED_LEGAL {
            bail!(
                "radio start blocked: set LORA_FREQUENCY_HZ to a frequency permitted in \
                 Nepal and then set FREQUENCY_CONFIRMED_LEGAL = true in src/radio.rs"
            );
        }

        self.hard_reset();

        let version = self.read_reg(REG_VERSION)?;
        if version != EXPECTED_VERSION {
            bail!(
                "SX127x not found: RegVersion = 0x{:02X} (expected 0x12). \
                 Check 3.3V, GND, NSS(GPIO5), SCK(18), MOSI(23), MISO(19), RST(14)",
                version
            );
        }

        // LoRa mode can only be switched while in sleep.
        self.write_reg(REG_OP_MODE, MODE_SLEEP)?;
        FreeRtos::delay_ms(10);
        self.write_reg(REG_OP_MODE, LONG_RANGE | MODE_SLEEP)?;
        FreeRtos::delay_ms(10);
        let op = self.read_reg(REG_OP_MODE)?;
        if op != (LONG_RANGE | MODE_SLEEP) {
            bail!("could not enter LoRa sleep mode (RegOpMode = 0x{:02X})", op);
        }

        // Frequency: FRF = freq * 2^19 / 32 MHz
        let frf = (((LORA_FREQUENCY_HZ as u64) << 19) / 32_000_000) as u32;
        self.write_reg(REG_FRF_MSB, (frf >> 16) as u8)?;
        self.write_reg(REG_FRF_MID, (frf >> 8) as u8)?;
        self.write_reg(REG_FRF_LSB, frf as u8)?;

        // Modem: explicit header, CRC on
        self.write_reg(
            REG_MODEM_CONFIG1,
            (BW_CODE << 4) | ((CODING_RATE_DENOM - 4) << 1),
        )?;
        self.write_reg(REG_MODEM_CONFIG2, (SPREADING_FACTOR << 4) | 0x04)?;
        let m3 = 0x04 | if LOW_DATA_RATE_OPT { 0x08 } else { 0x00 }; // AGC auto + LDRO
        self.write_reg(REG_MODEM_CONFIG3, m3)?;
        self.write_reg(REG_DETECT_OPTIMIZE, 0x03)?; // SF7..SF12
        self.write_reg(REG_DETECTION_THRESHOLD, 0x0A)?;
        self.write_reg(REG_PREAMBLE_MSB, (PREAMBLE_LEN >> 8) as u8)?;
        self.write_reg(REG_PREAMBLE_LSB, PREAMBLE_LEN as u8)?;
        self.write_reg(REG_SYNC_WORD, SYNC_WORD)?;

        // PA_BOOST output, power = 2 + OutputPower dBm (no +20 dBm mode).
        self.write_reg(REG_PA_CONFIG, 0x80 | (TX_POWER_DBM - 2))?;

        self.write_reg(REG_FIFO_TX_BASE, 0x00)?;
        self.write_reg(REG_FIFO_RX_BASE, 0x00)?;
        self.write_reg(REG_DIO_MAPPING1, 0x00)?;
        self.write_reg(REG_IRQ_FLAGS, 0xFF)?;

        // Read-back verification (catches flaky SPI wiring).
        if self.read_reg(REG_SYNC_WORD)? != SYNC_WORD
            || self.read_reg(REG_FRF_MSB)? != (frf >> 16) as u8
            || self.read_reg(REG_FRF_LSB)? != frf as u8
        {
            bail!("register read-back mismatch after configuration (SPI wiring?)");
        }

        self.set_mode(MODE_STDBY)?;
        Ok(())
    }

    /// Puts the radio in continuous receive mode.
    pub fn start_receive(&mut self) -> Result<()> {
        self.write_reg(REG_IRQ_FLAGS, 0xFF)?;
        self.write_reg(REG_FIFO_RX_BASE, 0x00)?;
        self.write_reg(REG_FIFO_ADDR_PTR, 0x00)?;
        self.set_mode(MODE_RX_CONT)
    }

    /// Transmits one packet (blocks for the airtime, typically 100-400 ms),
    /// then returns to receive mode.
    pub fn transmit(&mut self, payload: &[u8]) -> Result<()> {
        if payload.is_empty() || payload.len() > MAX_PAYLOAD {
            bail!("invalid payload length {}", payload.len());
        }
        self.set_mode(MODE_STDBY)?;
        self.write_reg(REG_FIFO_TX_BASE, 0x00)?;
        self.write_reg(REG_FIFO_ADDR_PTR, 0x00)?;
        self.write_fifo(payload)?;
        self.write_reg(REG_PAYLOAD_LENGTH, payload.len() as u8)?;
        self.write_reg(REG_IRQ_FLAGS, 0xFF)?;
        self.set_mode(MODE_TX)?;

        let start = Instant::now();
        loop {
            if self.read_reg(REG_IRQ_FLAGS)? & IRQ_TX_DONE != 0 {
                break;
            }
            if start.elapsed() > TX_TIMEOUT {
                let _ = self.set_mode(MODE_STDBY);
                bail!("TX timeout (TxDone never set)");
            }
            FreeRtos::delay_ms(1);
        }
        self.write_reg(REG_IRQ_FLAGS, IRQ_TX_DONE)?;
        self.start_receive()
    }

    /// Non-blocking: returns a packet if one with a valid CRC has arrived.
    pub fn poll_receive(&mut self) -> Result<Option<Received>> {
        let irq = self.read_reg(REG_IRQ_FLAGS)?;
        if irq & IRQ_RX_DONE == 0 {
            return Ok(None);
        }
        self.write_reg(REG_IRQ_FLAGS, 0xFF)?;
        if irq & IRQ_CRC_ERROR != 0 {
            return Ok(None); // corrupted packet: drop
        }
        let len = self.read_reg(REG_RX_NB_BYTES)? as usize;
        if len == 0 || len > MAX_PAYLOAD {
            return Ok(None);
        }
        let current = self.read_reg(REG_FIFO_RX_CURRENT)?;
        self.write_reg(REG_FIFO_ADDR_PTR, current)?;
        let data = self.read_fifo(len)?;
        let snr_db = (self.read_reg(REG_PKT_SNR)? as i8) as f32 / 4.0;
        let rssi_dbm = -164 + self.read_reg(REG_PKT_RSSI)? as i32; // low-frequency port
        Ok(Some(Received { data, rssi_dbm, snr_db }))
    }
}
