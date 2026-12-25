# RESCUE-LINK User Manual

Welcome to the **RESCUE-LINK** 3D Emergency Monitoring Station user manual. This guide mirrors the 10-chapter interactive **RESCUE-LINK USER MANUAL** hardcover book resting on the right side of the 3D control desk inside the application.

---

## Chapter 1 — Introduction

### What RESCUE-LINK Is
RESCUE-LINK is an offline, low-power emergency communication prototype built around ESP32-WROOM-32 microcontrollers, Ra-02 (SX1278) LoRa radio modules, and a native Linux 3D desktop monitoring station written in Rust and Bevy.

### Why It Exists
During earthquakes, floods, landslides, remote trekking incidents, or infrastructure outages, cellular towers and internet links are often the first systems to fail. People in distress still need a simple, single-button way to signal an emergency to a nearby base camp or rescue desk.

### Problems RESCUE-LINK Addresses
- Zero dependency on cellular service, Wi-Fi routers, or cloud accounts.
- Simple two-button physical distress signaling (`SOS` and `MEDICAL`) operable under stress.
- Automatic retry and radio acknowledgement (`ACK`) so field transmitters know when a base station decoded a packet.
- Clear, distraction-free 3D operator monitoring with automatic local CSV logging and duplicate suppression.

### How It Works End-to-End
1. A field user presses the Red (`SOS`) or Green (`MEDICAL`) button on **Device A**.
2. Device A generates a unique Request ID and broadcasts an ASCII packet over **433 MHz LoRa radio**.
3. **Device B** (plugged into the operator's laptop via USB) receives the LoRa packet and immediately transmits a radio `ACK` back to Device A.
4. Device B forwards the received request and signal strength (`RSSI`) over USB serial (`115200` baud) to the laptop dashboard.
5. The dashboard identifies the sender from its real Node ID, filters duplicate retries, highlights the alert immediately, and appends the record to `dashboard/emergency_log.csv`.

> **Current Implementation Status:** Device A firmware (`rescue-link-device-a/`) is **completed**, the 3D Laptop Dashboard (`dashboard/`) is **implemented**, and Device B firmware (`rescue-link-device-b/`) is **under development**.

---

## Chapter 2 — System Architecture

```text
[ DEVICE A ]  --- 433 MHz LoRa --->  [ DEVICE B ]  --- USB Serial --->  [ DASHBOARD ]
Field Sender  <-- Radio ACK (LoRa)--  USB Receiver   <-- Handshake -->   Linux 3D App
```

| Component | Role | Status |
|---|---|---|
| **Device A (Emergency Transmitter)** | Handheld ESP32-WROOM-32 + Ra-02 SX1278 with SOS/Medical buttons and Red/Green LEDs. Transmits `REQ` packets and retries up to 3 times waiting 3000 ms for an exact `ACK`. | Completed |
| **Device B (Rescue Receiver)** | Base-station ESP32-WROOM-32 + Ra-02 SX1278 connected to the laptop via USB. Receives LoRa packets, sends immediate LoRa `ACK`s, verifies identity over USB handshake, and forwards `REQ` records with RSSI. | Under development |
| **Laptop Dashboard** | Native Linux Rust + Bevy 3D monitoring station. Automatically discovers and verifies Device B over USB, tracks real Device A senders, suppresses duplicates, logs CSV history, and embeds this interactive manual. | Implemented |

### Separation of Radio vs. USB Links
- **Over LoRa (433 MHz):** Only Device A and Device B communicate over radio. Radio `ACK` transmission belongs strictly to Device B.
- **Over USB Serial (115200 baud, 8N1):** The dashboard sends only the verification handshake (`HOST|RESCUE_LINK|DASHBOARD|1`). Plugging in Device B establishes USB communication to the receiver only—it does not mean Device A is currently in radio range.

---

## Chapter 3 — Understanding the Dashboard

```text
+-----------------+   +-------------------------------+   +---------------+
|  DEVICES PANEL  |   |   MAIN MONITORING DISPLAY     |   |  3D MANUAL    |
|  Device B (USB) |   |   Status | Latest Alert Card  |   |  BOOK ON DESK |
|  Device A (RF)  |   |   Search | Filters | Table    |   | (Click / M)   |
+-----------------+   +-------------------------------+   +---------------+
[3D Dev A] [3D Dev B] [ HOME | MAIN | DEVICES | SCAN | SOS | USER MANUAL ]
```

### Main Sections & Controls
1. **Main Monitoring Display (Center 3D Screen):**
   - **Top Status Bar:** `RESCUE-LINK` title, live verified Device B status badge, unreviewed SOS/Medical counter, `Manual (M)` button, Graphics Quality selector (`LOW` / `MED` / `HIGH`), and live FPS indicator.
   - **Latest Emergency Request Card:** Always pinned near the top; highlights the newest unreviewed `SOS` (red) or `MEDICAL` (green) request with `Mark as Reviewed`.
   - **History Toolbar & Table:** Search bar (`/`), `All` / `SOS` / `Medical` filters, `Export CSV`, scrollable history table with separate `RADIO ACK` and `OPERATOR` status columns, and Selected Request Details drawer.
   - **Physical Alert Lightbar:** Mounted atop the center monitor; pulses red for unreviewed SOS, green for unreviewed Medical or ready monitoring, and stays dark when disconnected with no active alerts.
2. **Left 3D Devices Overview Panel & Hardware Bay:**
   - Displays the live link pipeline (`DEVICE A -> LoRa -> DEVICE B -> USB -> DASHBOARD`) and separate panels for **Device B (USB Receiver)** and **Device A (LoRa Emergency Senders)**.
   - Physical **3D Device A** and **3D Device B** models rest on the left desk mat with live status LEDs and subtle LoRa / USB link indicators. Click either 3D device to open and focus its panel.
3. **Interactive 3D User Manual Book (Right Desk):**
   - Realistic hardcover `RESCUE-LINK USER MANUAL` book on the right desk surface. Click the book (or press `M` / `F1`) for a smooth opening animation into the searchable 10-chapter reader. Your last-read chapter and page are remembered locally in `dashboard/operator_prefs.txt`.
4. **Front 3D Control Bar (6 Tactile 3D Buttons):**
   - `HOME` | `MAIN VIEW` | `DEVICES` | `AUTO-SCAN / STOP SCAN / DISCONNECT` | `SOS ONLY` | `USER MANUAL`.

### Navigation & Keyboard Shortcuts
- **Left-click:** Click any 3D control button, 3D screen control, 3D Device A / B unit, or the 3D Manual Book.
- **Right-drag / Middle-drag:** Orbit camera (`Shift + Right-drag` to pan).
- **Mouse Wheel:** Scroll Requests table (when hovering over Main Screen) or zoom camera.
- **Keyboard:** `1`/`H`/`R` (Home), `2` (Main Screen), `3` (Devices), `M`/`F1` (User Manual), `/` (Search), `Left`/`Right` (turn manual pages), `Esc` (close manual, onboarding, search, details, or export).

---

## Chapter 4 — Connecting the Receiver (Device B)

### Automatic Discovery & Identity Verification
1. Launch the dashboard (`cd dashboard && cargo run --release`). By default, **Auto-Scan** is enabled and status reads **`Searching for receiver`**.
2. Plug **Device B** into your laptop with a data-capable USB cable.
3. The dashboard detects the new USB port (**`Receiver detected`**) and runs the identity handshake (**`Verifying identity`**) by sending `HOST|RESCUE_LINK|DASHBOARD|1`.
4. Only after Device B replies `HELLO|RESCUE_LINK|DEVICE_B|<ver>` does the dashboard mark it **`Connected`** (`Identity: Verified`).
5. Once Device B sends `STATUS|DEVICE_B|READY`, the status upgrades to **`Receiver ready`** and Device B's READY LED glows bright green.
6. Non-RESCUE-LINK USB devices (including Device A if plugged in for power) fail verification cleanly, are closed safely, and are never falsely marked Connected.

### Manual Port Selection & Safe Disconnection
- Open the **Devices Panel** (`3`) to view detected USB ports (`/dev/ttyUSB0`, `/dev/ttyACM0`, etc.), click **Refresh**, select a port, and click **Connect** (still verifies identity!).
- Click **Disconnect** before unplugging Device B safely.
- If Device B is unplugged unexpectedly while **Auto-Scan** is ON, all emergency history is preserved and the dashboard automatically resumes searching and reconnects/re-verifies when Device B returns.

---

## Chapter 5 — Monitoring Emergency Requests

- **SOS (Red):** Urgent life-safety/distress alert triggered by Device A's red button.
- **MEDICAL (Green):** Medical assistance alert triggered by Device A's green button.
- **Inspecting Details:** Click any table row to view Type, Node ID, Request ID, Timestamp, RSSI, and Radio ACK status in the bottom details bar.
- **Device ID (`NODE01`):** 1–16 characters `[A-Za-z0-9_]` identifying the transmitting node.
- **Request ID (`9F3A12C4-0001`):** Random 8-hex boot session + sequence number. Device A reuses the same Request ID across up to 3 retry attempts; the dashboard deduplicates identical Request IDs automatically.
- **Timestamps:** Recorded from the laptop's local clock (`YYYY-MM-DD HH:MM:SS`) upon arrival.
- **RSSI (Signal Strength in dBm):**
  - `-40` to `-75 dBm`: Strong signal
  - `-76` to `-95 dBm`: Moderate signal
  - `-96` to `-115 dBm`: Weak signal near edge of range
  - `Unavailable` / `—`: Valid 4-field packet without trailing RSSI

---

## Chapter 6 — Emergency History

- **Automatic Storage:** Every unique emergency request is appended immediately to `dashboard/emergency_log.csv` (`timestamp,device_id,request_id,emergency_type,rssi`) and reloaded automatically on startup (damaged rows are skipped without losing valid history).
- **Search & Filter:** Press `/` or click the Search bar to match Node ID, Request ID, timestamp, or type. Filter with `All`, `SOS`, or `Medical` (or the physical `SOS ONLY` 3D button).
- **Mark as Reviewed:** Click `Mark as Reviewed` on the top spotlight card or inside Request Details to record human operator review.
- **Export CSV:** Click `Export CSV`, choose `Scope: All` or `Scope: Filtered`, review the suggested timestamped filename, and click `Save CSV`. Existing files are never silently overwritten.

---

## Chapter 7 — Device Status

### Device A (Emergency Sender)
Because Device A transmits only when an emergency button is pressed (no periodic heartbeats), the dashboard never claims Device A is currently "Online" or "Powered Off". Instead, it reports honest observed states per real Node ID (supporting multiple senders):
- **Not detected yet:** No LoRa packet received from any sender.
- **Message received:** A live LoRa request arrived from this Node ID during the current session.
- **Previously detected:** Sender appears in historical CSV logs from an earlier session, with no new transmission yet in this session.

### Device B (Rescue Receiver)
Displays exact lifecycle states: `Searching for receiver`, `Receiver detected`, `Verifying identity`, `Connecting`, `Connected` (verified identity), `Receiver ready` (verified + LoRa radio initialized), `Disconnected`, and `Connection error`, along with serial port, firmware version (if reported), last heartbeat, and last LoRa packet.

### Four Separate Events — Never Confuse Them
1. **Device B Connected (USB):** Verified USB serial link between laptop and Device B.
2. **LoRa Packet Received:** Device B decoded a valid `REQ` packet from Device A.
3. **Radio ACK Sent:** Device B transmitted `ACK|<DEV>|<REQ_ID>` back to Device A over LoRa.
4. **Human Operator Reviewed:** Operator clicked `Mark as Reviewed` on the dashboard.

---

## Chapter 8 — Troubleshooting

- **Receiver not detected:** Use a data-capable USB cable (not charge-only), try another USB port, check `ls /dev/ttyUSB* /dev/ttyACM*`, and ensure Auto-Scan is ON or click Refresh.
- **USB connection failure / Permission denied:** Add your Linux user to `dialout` (Ubuntu/Debian/Fedora: `sudo usermod -aG dialout $USER`) or `uucp` (Arch Linux: `sudo usermod -aG uucp $USER`), then log out and back in. Verify Device B replies to `HOST|RESCUE_LINK|DASHBOARD|1` with `HELLO|RESCUE_LINK|DEVICE_B|1`.
- **Serial port busy:** Close any other serial monitor or flasher (`espflash monitor`, `minicom`, `screen`, Arduino IDE).
- **No incoming requests / LoRa failure:** Confirm Device B shows `Receiver ready` (remember Device B firmware is still under development), verify matching radio parameters (`433 MHz`, `SF9`, `BW 125 kHz`, `CR 4/5`, `Sync Word 0x12`), and ensure antennas are tightly connected to the SMA ports.
- **Missing RSSI:** Normal when Device B sends the 4-field `REQ` format without `|<RSSI>`.
- **Repeated requests:** Device A retries up to 3 times if no ACK returns; the dashboard automatically deduplicates identical Request IDs.
- **Dashboard lag:** Select `LOW` in the top-right Quality selector, enable `Motion: Reduced` in the User Manual header, and always run `cargo run --release`.
- **Startup failure:** Ensure required Linux graphics/audio/udev packages are installed (Arch: `base-devel systemd-libs alsa-lib vulkan-icd-loader`; Ubuntu/Debian: `build-essential pkg-config libudev-dev libasound2-dev libwayland-dev libxkbcommon-dev libvulkan-dev`).

---

## Chapter 9 — Technical Information

- **Hardware:** ESP32-WROOM-32 + Ai-Thinker Ra-02 (SX1278 LoRa).
  - Device A Pinout: SPI3 (`SCK=18, MOSI=23, MISO=19, NSS=5, RST=14, DIO0=26`), Buttons (`SOS=GPIO32, MEDICAL=GPIO33`), LEDs (`Red=GPIO25, Green=GPIO27`).
- **LoRa Parameters (`rescue-link-device-a/src/radio.rs`):** `433.000 MHz`, `SF9`, `BW 125 kHz`, `CR 4/5`, `Sync Word 0x12`, `Preamble 8`, Explicit Header, CRC Enabled, Max Payload `60` bytes, TX Power `10 dBm`.
- **Serial Settings:** `115200` baud, 8N1, LF/CRLF. See [`docs/protocol.md`](protocol.md) for full message formats.
- **Project Structure:**
  - `dashboard/` — Native Rust + Bevy 3D monitoring station (Implemented)
  - `rescue-link-device-a/` — Completed ESP32 + SX1278 transmitter firmware (Untouched)
  - `rescue-link-device-b/` — Reserved for Device B receiver firmware (Under Development)
  - `docs/` — `protocol.md` and `USER_MANUAL.md`
- **Dependencies:**
  - Dashboard: Rust 2021, `bevy = "=0.20.1"`, `serialport = "4"`, `csv = "1"`, `chrono = "0.4"`.
  - Device A: Rust 1.77+, `esp-idf-hal = "0.45.2"`, `esp-idf-sys = "0.36.1"`, `anyhow = "1"`.

---

## Chapter 10 — Safety and Limitations

- **Student / Hackathon Prototype Only:** RESCUE-LINK is an educational prototype and is **not** a certified emergency response, dispatch, or life-safety system.
- **Never Rely On It Alone:** Never use RESCUE-LINK as the sole means of requesting emergency assistance. Always contact official emergency services and carry certified communication equipment.
- **RF & Environment Limitations:** LoRa coverage depends heavily on terrain, buildings, antenna placement, battery voltage, and RF interference, and packets in this prototype are unencrypted plain ASCII. Always confirm legal radio frequency regulations in your region.
- **ACK Disclaimer:** A radio `ACK` from Device B proves only that the receiver hardware decoded the packet—it does **not** guarantee a human operator saw the alert or dispatched rescue assistance.
