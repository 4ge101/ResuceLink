//! Non-blocking LED control. Call `update()` every loop iteration.

use anyhow::Result;
use esp_idf_hal::gpio::{AnyOutputPin, Output, PinDriver};
use std::time::{Duration, Instant};

const FAILURE_BLINK_PERIOD: Duration = Duration::from_millis(120);
const FAILURE_BLINK_TIME: Duration = Duration::from_millis(3000);

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub enum RedMode {
    Off,
    On,
    /// Blink with the given half-period.
    Blink(Duration),
    /// Blink quickly for 3 s from the given instant, then stay solid ON.
    Failure(Instant),
}

type Led = PinDriver<'static, AnyOutputPin, Output>;

fn drive(pin: &mut Led, on: bool) {
    let _ = if on { pin.set_high() } else { pin.set_low() };
}

pub struct Leds {
    red: Led,
    green: Led,
    mode: RedMode,
    red_level: bool,
    blink_phase: bool,
    last_toggle: Instant,
    green_off_at: Option<Instant>,
}

impl Leds {
    pub fn new(red: AnyOutputPin, green: AnyOutputPin) -> Result<Self> {
        let mut red = PinDriver::output(red)?;
        let mut green = PinDriver::output(green)?;
        drive(&mut red, false);
        drive(&mut green, false);
        Ok(Self {
            red,
            green,
            mode: RedMode::Off,
            red_level: false,
            blink_phase: true,
            last_toggle: Instant::now(),
            green_off_at: None,
        })
    }

    pub fn set_red_mode(&mut self, mode: RedMode) {
        self.mode = mode;
        self.blink_phase = true;
        self.last_toggle = Instant::now();
        self.update();
    }

    /// Lights green for `duration`. Call ONLY after a matching ACK.
    pub fn pulse_green(&mut self, duration: Duration) {
        drive(&mut self.green, true);
        self.green_off_at = Some(Instant::now() + duration);
    }

    fn toggle_if_due(&mut self, now: Instant, period: Duration) -> bool {
        if now.duration_since(self.last_toggle) >= period {
            self.last_toggle = now;
            self.blink_phase = !self.blink_phase;
        }
        self.blink_phase
    }

    pub fn update(&mut self) {
        let now = Instant::now();
        let want_red = match self.mode {
            RedMode::Off => false,
            RedMode::On => true,
            RedMode::Blink(period) => self.toggle_if_due(now, period),
            RedMode::Failure(since) => {
                if now.duration_since(since) < FAILURE_BLINK_TIME {
                    self.toggle_if_due(now, FAILURE_BLINK_PERIOD)
                } else {
                    true
                }
            }
        };
        if want_red != self.red_level {
            drive(&mut self.red, want_red);
            self.red_level = want_red;
        }
        if let Some(t) = self.green_off_at {
            if now >= t {
                drive(&mut self.green, false);
                self.green_off_at = None;
            }
        }
    }
}