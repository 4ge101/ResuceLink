# RESCUE-LINK

Offline LoRa emergency communication prototype with a native Rust + Bevy 3D monitoring dashboard.

For full operating instructions, alert explanations, and troubleshooting, see the **[User Manual](docs/USER_MANUAL.md)** and **[Protocol Specification](docs/protocol.md)**.

---

## Quick Start

### 1. Install Dependencies
Install the stable Rust toolchain (`rustc` / `cargo`) and Linux graphics/serial libraries:

```bash
# Arch Linux
sudo pacman -S base-devel systemd-libs alsa-lib vulkan-icd-loader

# Ubuntu / Debian
sudo apt install build-essential pkg-config libudev-dev libasound2-dev libwayland-dev libxkbcommon-dev libvulkan-dev
```

Grant serial port access (log out and back in afterward):
```bash
sudo usermod -aG uucp $USER     # Arch Linux
sudo usermod -aG dialout $USER  # Ubuntu / Debian / Fedora
```

### 2. Build the Application
```bash
cd dashboard
cargo build --release
```

### 3. Run the Application
```bash
cd dashboard
cargo run --release
```

### 4. Connect Device B
1. Plug the **Device B** USB receiver into your laptop.
2. On the **Left 3D Panel**, click **Refresh**, select the serial port (e.g., `/dev/ttyUSB0`), and click **Connect** (or press the physical **CONNECT** 3D button).
3. Confirm the status badge turns green (`Receiver Connected`).

### 5. Monitor Incoming Requests
- Incoming **SOS** (red) and **Medical** (green) requests appear immediately in the top spotlight card on the **Main 3D Screen** and are automatically logged to `dashboard/emergency_log.csv`.
- Click any row to inspect details, click **Mark as Reviewed** after operator action, or click **Export CSV** to save a copy.

---

## Project Layout

- `dashboard/` — Native Rust 3D monitoring station (`bevy = "=0.20.1"`, `serialport`, `csv`)
- `rescue-link-device-a/` — Completed ESP32 + SX1278 emergency transmitter firmware (preserved read-only)
- `rescue-link-device-b/` — Reserved for Device B receiver firmware (under development)
- `docs/USER_MANUAL.md` — Complete beginner-friendly operator manual
- `docs/protocol.md` — Exact LoRa and USB serial protocol specification
