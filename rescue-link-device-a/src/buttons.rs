//! Debounced, active-low buttons with internal pull-ups.

use anyhow::Result;
use esp_idf_hal::gpio::{AnyIOPin, Input, PinDriver, Pull};
use std::time::{Duration, Instant};

use crate::protocol::EmergencyKind;

/// A level must be stable this long before it is accepted.
const DEBOUNCE: Duration = Duration::from_millis(30);

struct DebouncedButton {
    pin: PinDriver<'static, AnyIOPin, Input>,
    stable_pressed: bool,
    last_raw_pressed: bool,
    last_change: Instant,
}

impl DebouncedButton {
    fn new(pin: AnyIOPin) -> Result<Self> {
        let mut pin = PinDriver::input(pin)?;
        pin.set_pull(Pull::Up)?;
        let pressed = pin.is_low();
        // If held at boot, treat as already pressed: no event until released.
        Ok(Self {
            pin,
            stable_pressed: pressed,
            last_raw_pressed: pressed,
            last_change: Instant::now(),
        })
    }

    /// Instantaneous (not debounced) state, used for wiring diagnostics.
    fn raw_pressed(&self) -> bool {
        self.pin.is_low()
    }

    /// Returns true once per debounced press (falling edge).
    fn update(&mut self) -> bool {
        let raw = self.pin.is_low();
        let now = Instant::now();
        if raw != self.last_raw_pressed {
            self.last_raw_pressed = raw;
            self.last_change = now;
        } else if raw != self.stable_pressed && now.duration_since(self.last_change) >= DEBOUNCE {
            self.stable_pressed = raw;
            return raw;
        }
        false
    }
}

pub struct Buttons {
    sos: DebouncedButton,
    medical: DebouncedButton,
}

impl Buttons {
    pub fn new(sos: AnyIOPin, medical: AnyIOPin) -> Result<Self> {
        Ok(Self {
            sos: DebouncedButton::new(sos)?,
            medical: DebouncedButton::new(medical)?,
        })
    }

    /// Raw (SOS, MEDICAL) pressed states, for diagnostics only.
    pub fn raw_levels(&self) -> (bool, bool) {
        (self.sos.raw_pressed(), self.medical.raw_pressed())
    }

    /// Call frequently. Returns a new press event, if any. SOS wins if both
    /// buttons produce an event in the same call.
    pub fn poll(&mut self) -> Option<EmergencyKind> {
        let sos = self.sos.update();
        let medical = self.medical.update();
        if sos {
            Some(EmergencyKind::Sos)
        } else if medical {
            Some(EmergencyKind::Medical)
        } else {
            None
        }
    }
}