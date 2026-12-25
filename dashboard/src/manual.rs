//! Complete 10-chapter RESCUE-LINK Operator Manual & 5-step First-Launch Onboarding.
//! Grounded strictly in the actual implemented codebase (Device A completed,
//! Dashboard implemented, Device B firmware under development).

#[derive(Clone, Copy, Debug)]
pub enum ManualBlock {
    Heading(&'static str),
    Paragraph(&'static str),
    Bullet(&'static str),
    Code(&'static str),
    Note(&'static str),
    Warning(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct ManualPage {
    pub subtitle: &'static str,
    pub blocks: &'static [ManualBlock],
}

#[derive(Clone, Copy, Debug)]
pub struct ManualChapter {
    pub number: usize,
    pub short_title: &'static str,
    pub title: &'static str,
    pub pages: &'static [ManualPage],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualSearchMatch {
    pub chapter_idx: usize,
    pub page_idx: usize,
    pub chapter_number: usize,
    pub chapter_title: &'static str,
    pub page_subtitle: &'static str,
    pub snippet: String,
}

#[derive(Clone, Copy, Debug)]
pub struct OnboardingStep {
    pub number: usize,
    pub title: &'static str,
    pub summary: &'static str,
    pub points: &'static [&'static str],
}

pub const ONBOARDING_STEPS: &[OnboardingStep] = &[
    OnboardingStep {
        number: 1,
        title: "Welcome to RESCUE-LINK",
        summary: "RESCUE-LINK is an offline emergency monitoring station designed for areas without cellular or internet coverage.",
        points: &[
            "Emergency SOS and Medical alerts travel over 433 MHz LoRa radio—no Wi-Fi, SIM card, or cloud server required.",
            "Every received alert is displayed immediately on the 3D Main Screen and logged to a local CSV file.",
            "You can reopen the full 10-chapter User Manual anytime by clicking the physical RESCUE-LINK book on the right side of the desk (or pressing M).",
        ],
    },
    OnboardingStep {
        number: 2,
        title: "Device A — Field Emergency Transmitter",
        summary: "Device A is a handheld ESP32 + Ra-02 SX1278 LoRa transmitter carried by people in the field (firmware completed).",
        points: &[
            "Features two physical emergency buttons: Red (SOS) and Green (MEDICAL), plus red and green status LEDs.",
            "Sends a compact LoRa packet (REQ|<DEVICE_ID>|<REQUEST_ID>|<TYPE>) and retries up to 3 times if no radio ACK arrives.",
            "Because Device A does not send periodic background heartbeats, the dashboard identifies it when real emergency packets arrive and honestly shows Last Heard status.",
        ],
    },
    OnboardingStep {
        number: 3,
        title: "Device B — Rescue Station USB Receiver",
        summary: "Device B is the base-station ESP32 + SX1278 LoRa receiver that plugs into your laptop over USB (firmware under development).",
        points: &[
            "Listens continuously on 433 MHz LoRa for packets from Device A nodes.",
            "Immediately transmits ACK|<DEVICE_ID>|<REQUEST_ID> back to Device A over LoRa, then forwards REQ|... over USB serial at 115200 baud.",
            "The dashboard verifies Device B using a handshake (HOST <-> HELLO|RESCUE_LINK|DEVICE_B) before marking it Connected.",
        ],
    },
    OnboardingStep {
        number: 4,
        title: "Automatic Receiver Detection",
        summary: "Just plug Device B into a data-capable USB port—the dashboard searches and verifies automatically.",
        points: &[
            "On startup, the dashboard enters 'Searching for receiver' mode and safely probes newly plugged-in USB serial ports.",
            "Non-RESCUE-LINK USB devices are rejected safely and never falsely marked Connected.",
            "You can also view the Left 3D Devices Panel (press 3) or click the 3D Device A / Device B models on the desk to inspect ports, status, and manual connect controls.",
        ],
    },
    OnboardingStep {
        number: 5,
        title: "Monitoring & Reviewing Alerts",
        summary: "Critical alerts stay pinned at the top of the Main Monitoring Display until a human operator reviews them.",
        points: &[
            "SOS requests highlight in red; Medical requests highlight in green; duplicate retries with the same Request ID are filtered automatically.",
            "Click any table row to inspect details, filter by SOS/Medical, search with '/', or export history to CSV.",
            "Remember: a radio ACK confirms packet arrival at Device B—clicking 'Mark as Reviewed' records human operator attention.",
        ],
    },
];

pub const MANUAL_CHAPTERS: &[ManualChapter] = &[
    // =========================================================================
    // CHAPTER 1
    // =========================================================================
    ManualChapter {
        number: 1,
        short_title: "1. Introduction",
        title: "Chapter 1 — Introduction",
        pages: &[
            ManualPage {
                subtitle: "What RESCUE-LINK Is & Why It Exists",
                blocks: &[
                    ManualBlock::Heading("What is RESCUE-LINK?"),
                    ManualBlock::Paragraph(
                        "RESCUE-LINK is an offline, low-power emergency communication prototype built around ESP32 microcontrollers, Ra-02 (SX1278) LoRa radio modules, and a native Linux 3D desktop monitoring station written in Rust and Bevy.",
                    ),
                    ManualBlock::Heading("Why It Exists"),
                    ManualBlock::Paragraph(
                        "During earthquakes, floods, landslides, remote trekking incidents, or infrastructure outages, cellular towers and internet links are often the first systems to fail. People in distress still need a simple, single-button way to signal an emergency to a nearby base camp or rescue desk.",
                    ),
                    ManualBlock::Heading("Problems RESCUE-LINK Addresses"),
                    ManualBlock::Bullet("Zero dependency on cellular service, Wi-Fi routers, or cloud accounts."),
                    ManualBlock::Bullet("Simple two-button physical distress signaling (SOS and MEDICAL) operable under stress."),
                    ManualBlock::Bullet("Automatic retry and radio acknowledgement so field transmitters know when a base station received a packet."),
                    ManualBlock::Bullet("Clear, distraction-free operator monitoring with automatic local CSV logging and duplicate suppression."),
                ],
            },
            ManualPage {
                subtitle: "How the System Works End-to-End",
                blocks: &[
                    ManualBlock::Heading("Step-by-Step Operational Flow"),
                    ManualBlock::Bullet("1. A field user presses the Red (SOS) or Green (MEDICAL) button on Device A."),
                    ManualBlock::Bullet("2. Device A generates a unique Request ID and broadcasts an ASCII packet over 433 MHz LoRa radio."),
                    ManualBlock::Bullet("3. Device B (plugged into the operator's laptop via USB) receives the LoRa packet and immediately replies with a radio ACK over LoRa."),
                    ManualBlock::Bullet("4. Device B forwards the received request and signal strength (RSSI) over USB serial (115200 baud) to the laptop dashboard."),
                    ManualBlock::Bullet("5. The dashboard registers the sender's real Node ID, filters any duplicate retries, displays the alert immediately, flashes the alert lightbar, and appends the record to emergency_log.csv."),
                    ManualBlock::Note(
                        "Project status honesty: Device A firmware is completed, the 3D Laptop Dashboard is implemented, and Device B firmware is currently under development. Never assume live radio tests have passed until Device B firmware is flashed and verified on hardware.",
                    ),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 2
    // =========================================================================
    ManualChapter {
        number: 2,
        short_title: "2. Architecture",
        title: "Chapter 2 — System Architecture",
        pages: &[
            ManualPage {
                subtitle: "Hardware & Software Roles",
                blocks: &[
                    ManualBlock::Heading("End-to-End Signal Path"),
                    ManualBlock::Code(
                        "  [ DEVICE A ]  --- 433 MHz LoRa --->  [ DEVICE B ]  --- USB Serial --->  [ DASHBOARD ]\n  Field Sender  <-- Radio ACK (LoRa)--  USB Receiver   <-- Handshake -->   Linux 3D App",
                    ),
                    ManualBlock::Heading("Device A — Emergency Transmitter (Completed)"),
                    ManualBlock::Paragraph(
                        "Handheld ESP32-WROOM-32 wired to an Ra-02 SX1278 LoRa radio, two physical buttons (SOS on GPIO32, MEDICAL on GPIO33), and two status LEDs (Red on GPIO25, Green on GPIO27). Transmits REQ packets and waits up to 3 attempts (3000 ms each) for an exact ACK.",
                    ),
                    ManualBlock::Heading("Device B — Rescue Station Receiver (Under Development)"),
                    ManualBlock::Paragraph(
                        "Base-station ESP32-WROOM-32 + Ra-02 SX1278 plugged into the laptop over USB. Handles all LoRa reception and immediate LoRa ACK transmission, identifies itself to the dashboard via USB handshake, and forwards verified emergency packets with RSSI.",
                    ),
                    ManualBlock::Heading("Laptop Dashboard (Implemented)"),
                    ManualBlock::Paragraph(
                        "Native Rust + Bevy 3D monitoring station running on Linux. Automatically discovers and verifies Device B over USB serial, tracks real Device A senders from incoming packets, prevents duplicate retries, persists CSV logs, and provides this built-in manual.",
                    ),
                ],
            },
            ManualPage {
                subtitle: "Separation of Radio vs. USB Responsibilities",
                blocks: &[
                    ManualBlock::Heading("How Information Travels"),
                    ManualBlock::Bullet("Over the air (LoRa): Only Device A and Device B use LoRa radio. Packets are plain ASCII separated by '|' with no trailing newline."),
                    ManualBlock::Bullet("Over USB Serial (115200 baud, 8N1): The dashboard sends only the short identity handshake (HOST|RESCUE_LINK|DASHBOARD|1) to verify Device B. Device B responds with HELLO|RESCUE_LINK|DEVICE_B|..., status lines, optional heartbeats, and forwarded REQ|... records."),
                    ManualBlock::Bullet("Radio ACKs belong strictly to Device B: The laptop dashboard never transmits LoRa ACK packets and never fakes radio acknowledgements."),
                    ManualBlock::Note(
                        "Because USB communication and LoRa communication are completely separate links, plugging in Device B only establishes USB connectivity to the base station—it does NOT mean Device A is currently in radio range.",
                    ),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 3
    // =========================================================================
    ManualChapter {
        number: 3,
        short_title: "3. Dashboard Guide",
        title: "Chapter 3 — Understanding the Dashboard",
        pages: &[
            ManualPage {
                subtitle: "3D Control Station Layout",
                blocks: &[
                    ManualBlock::Heading("Workstation Overview (Home View)"),
                    ManualBlock::Code(
                        "  +-----------------+   +-------------------------------+   +---------------+\n  |  DEVICES PANEL  |   |   MAIN MONITORING DISPLAY     |   |  3D MANUAL    |\n  |  Device B (USB) |   |   Status | Latest Alert Card  |   |  BOOK ON DESK |\n  |  Device A (RF)  |   |   Search | Filters | Table    |   | (Click / M)   |\n  +-----------------+   +-------------------------------+   +---------------+\n  [3D Dev A] [3D Dev B] [ HOME | MAIN | DEVICES | SCAN | SOS | EXPORT ]",
                    ),
                    ManualBlock::Heading("Main Monitoring Display (Center 3D Monitor)"),
                    ManualBlock::Bullet("Top Status Bar: RESCUE-LINK title, live Device B status pill, unreviewed SOS/Medical badge, Manual quick button, Quality selector (LOW / MED / HIGH), and live FPS."),
                    ManualBlock::Bullet("Latest Emergency Alert Card: Pinned at the top. Highlights the newest unreviewed SOS (red) or Medical (green) request with a 'Mark as Reviewed' button."),
                    ManualBlock::Bullet("History Toolbar & Table: Live search box, All / SOS / Medical filter buttons, Export CSV button, scrollable alert rows, and Selected Request Details strip."),
                    ManualBlock::Bullet("Top Physical Alert Lightbar: Pulses red for unreviewed SOS, green for unreviewed Medical or normal ready monitoring, and stays dark when disconnected with no active alerts."),
                ],
            },
            ManualPage {
                subtitle: "Devices Panel, 3D Hardware & Controls",
                blocks: &[
                    ManualBlock::Heading("Left 3D Devices Overview Panel & Desk Hardware Bay"),
                    ManualBlock::Bullet("Pipeline Header: Shows DEVICE A -> LoRa -> DEVICE B -> USB -> DASHBOARD with live status dots."),
                    ManualBlock::Bullet("3D Device A & Device B Models: Sitting on the left anti-static desk mat with live status LEDs and subtle LoRa / USB link indicators. Click either 3D device to open and focus its information panel."),
                    ManualBlock::Heading("Front 3D Control Bar & Interactive Manual Book"),
                    ManualBlock::Bullet("6 Tactile 3D Buttons: HOME (reset view), MAIN VIEW (zoom main screen), DEVICES (focus devices bay), CONNECT / AUTO-SCAN (receiver control), SOS ONLY (quick filter), EXPORT CSV."),
                    ManualBlock::Bullet("3D User Manual Book (right desk): Click the book (or press M / F1) to open this interactive guide."),
                    ManualBlock::Heading("Camera & Keyboard Shortcuts"),
                    ManualBlock::Bullet("Right-drag (or Middle-drag): Orbit camera  |  Shift + Right-drag: Pan  |  Mouse Wheel: Scroll table (over Main Screen) or Zoom."),
                    ManualBlock::Bullet("Keys: [1 / H / R] Home  |  [2] Main Screen  |  [3] Devices  |  [M / F1] Manual  |  [/] Search  |  [Esc] Close overlay or drawer."),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 4
    // =========================================================================
    ManualChapter {
        number: 4,
        short_title: "4. Connecting Receiver",
        title: "Chapter 4 — Connecting the Receiver (Device B)",
        pages: &[
            ManualPage {
                subtitle: "Automatic Discovery & Identity Verification",
                blocks: &[
                    ManualBlock::Heading("Plug-and-Play Automatic Detection"),
                    ManualBlock::Bullet("1. Start the dashboard. By default, Auto-Scan is ON and the status shows 'Searching for receiver'."),
                    ManualBlock::Bullet("2. Plug Device B into your laptop using a data-capable USB cable (avoid charge-only cables)."),
                    ManualBlock::Bullet("3. The dashboard detects the USB serial port ('Receiver detected') and runs the identity handshake ('Verifying identity') by sending HOST|RESCUE_LINK|DASHBOARD|1."),
                    ManualBlock::Bullet("4. Only after Device B replies with HELLO|RESCUE_LINK|DEVICE_B|<ver> does the dashboard mark it 'Connected'."),
                    ManualBlock::Bullet("5. When Device B reports STATUS|DEVICE_B|READY, the status upgrades to 'Receiver ready' and the Device B READY LED lights bright green."),
                    ManualBlock::Note(
                        "Invalid USB devices (including Device A if plugged into the laptop for power) will fail verification cleanly, be ignored safely, and will NEVER be marked Connected.",
                    ),
                ],
            },
            ManualPage {
                subtitle: "Manual Port Control & Safe Disconnection",
                blocks: &[
                    ManualBlock::Heading("Manual Port Selection (Devices Panel)"),
                    ManualBlock::Bullet("Press 3 or click the Devices Panel to view all detected USB serial ports (e.g., /dev/ttyUSB0 or /dev/ttyACM0)."),
                    ManualBlock::Bullet("Click 'Refresh' to rescan immediately, click a port in the list to highlight it, and click 'Connect' to verify and attach to that specific port."),
                    ManualBlock::Bullet("Toggle 'Auto-Scan' ON if you want automatic background discovery and auto-reconnection after unplugging."),
                    ManualBlock::Heading("How to Identify a Successful Connection"),
                    ManualBlock::Bullet("Top bar status pill turns green ('Device B Connected' or 'Device B Ready')."),
                    ManualBlock::Bullet("Device B card shows Identity: Verified, Serial Port, Firmware version (if reported), and Receiver Initialization state."),
                    ManualBlock::Bullet("On the 3D Device B model, the PWR LED glows steady green, READY glows bright green once initialized, and RX blinks green on incoming data."),
                    ManualBlock::Heading("Disconnecting Safely"),
                    ManualBlock::Paragraph(
                        "Click 'Disconnect' on the Devices Panel (or on the front 3D Control Bar) before unplugging Device B. If Device B is unplugged unexpectedly while Auto-Scan is ON, all history is preserved and the dashboard automatically returns to 'Searching for receiver' until Device B is reconnected.",
                    ),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 5
    // =========================================================================
    ManualChapter {
        number: 5,
        short_title: "5. Monitoring Requests",
        title: "Chapter 5 — Monitoring Emergency Requests",
        pages: &[
            ManualPage {
                subtitle: "SOS vs. Medical Alerts & Request Fields",
                blocks: &[
                    ManualBlock::Heading("Visual Priority"),
                    ManualBlock::Bullet("SOS (Controlled Red): Urgent life-safety or rescue distress sent by Device A's red button. Pulses the alert banner and physical top lightbar until an operator marks it reviewed."),
                    ManualBlock::Bullet("MEDICAL (Controlled Green): Medical assistance alert sent by Device A's green button. Highlighted in emerald until reviewed."),
                    ManualBlock::Heading("Inspecting Request Details"),
                    ManualBlock::Paragraph(
                        "Click any row in the Requests table to open the Selected Request Details strip at the bottom of the Main Screen. It shows the alert type, Device ID, Request ID, exact local arrival timestamp, RSSI signal reading, Radio ACK report status, and review toggle.",
                    ),
                    ManualBlock::Heading("Understanding IDs & Timestamps"),
                    ManualBlock::Bullet("Device ID (e.g., NODE01): 1–16 alphanumeric/underscore characters set in Device A firmware identifying which field transmitter sent the alert."),
                    ManualBlock::Bullet("Request ID (e.g., 9F3A12C4-0001): Random 8-hex boot session ID plus a sequence number starting at 0001 for each new button press."),
                    ManualBlock::Bullet("Timestamp: Recorded by the laptop's local clock (YYYY-MM-DD HH:MM:SS) the instant the dashboard receives the packet."),
                ],
            },
            ManualPage {
                subtitle: "Interpreting RSSI & Duplicate Filtering",
                blocks: &[
                    ManualBlock::Heading("How to Read RSSI (Signal Strength)"),
                    ManualBlock::Paragraph(
                        "RSSI (Received Signal Strength Indicator) is reported by Device B in dBm (negative values—closer to 0 means stronger signal):",
                    ),
                    ManualBlock::Bullet("-40 to -75 dBm: Strong, clean radio link."),
                    ManualBlock::Bullet("-76 to -95 dBm: Moderate signal; reliable for SF9 LoRa."),
                    ManualBlock::Bullet("-96 to -115 dBm: Weak signal near edge of range; expect retries."),
                    ManualBlock::Bullet("Unavailable / '—': Device B forwarded the 4-field format without RSSI. The alert is still completely valid."),
                    ManualBlock::Heading("How Duplicate Retries Are Handled"),
                    ManualBlock::Paragraph(
                        "Device A transmits every emergency up to 3 times if it does not hear a radio ACK, reusing the exact same Request ID. The dashboard tracks all seen Request IDs in memory and from loaded CSV history, so repeated retries of the same emergency never create duplicate rows or duplicate CSV entries.",
                    ),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 6
    // =========================================================================
    ManualChapter {
        number: 6,
        short_title: "6. History & Export",
        title: "Chapter 6 — Emergency History",
        pages: &[
            ManualPage {
                subtitle: "Automatic Logging, Search & Filtering",
                blocks: &[
                    ManualBlock::Heading("How History Is Stored"),
                    ManualBlock::Paragraph(
                        "Every unique emergency request is appended immediately to dashboard/emergency_log.csv (columns: timestamp, device_id, request_id, emergency_type, rssi). On restart, the dashboard reloads this CSV automatically, safely skipping any damaged rows without losing valid history.",
                    ),
                    ManualBlock::Heading("Searching & Filtering"),
                    ManualBlock::Bullet("Search: Click the Search bar on the Main Screen (or press '/') and type any Device ID, Request ID, date/time fragment, or type ('sos', 'medical'). Press Enter or Esc when done."),
                    ManualBlock::Bullet("Type Filters: Click All, SOS, or Medical on the toolbar—or press the physical SOS ONLY 3D button on the front control bar."),
                    ManualBlock::Bullet("Scrolling: Hover over the Main Screen and use the mouse wheel, or click the Up / Down buttons in the table header."),
                ],
            },
            ManualPage {
                subtitle: "Marking Reviewed & Exporting CSV Files",
                blocks: &[
                    ManualBlock::Heading("Marking Requests as Reviewed"),
                    ManualBlock::Paragraph(
                        "Click 'Mark as Reviewed' on the top Latest Emergency card (or 'Mark Reviewed' inside Selected Request Details) once an operator has acknowledged and acted on the alert. Reviewed alerts turn calm and stop pulsing the alert lightbar, while remaining searchable in history.",
                    ),
                    ManualBlock::Heading("Exporting a CSV Copy"),
                    ManualBlock::Bullet("1. Click 'Export CSV' on the Main Screen toolbar or press the physical EXPORT CSV 3D button."),
                    ManualBlock::Bullet("2. Check the suggested timestamped filename (e.g., dashboard/emergency_export_20261215_160500.csv)."),
                    ManualBlock::Bullet("3. Click 'Scope: All' to switch between exporting all history or only your currently filtered/searched rows."),
                    ManualBlock::Bullet("4. Click 'Save CSV'. The dashboard never silently overwrites an existing file and shows a confirmation banner with the exact saved path."),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 7
    // =========================================================================
    ManualChapter {
        number: 7,
        short_title: "7. Device Status",
        title: "Chapter 7 — Device Status",
        pages: &[
            ManualPage {
                subtitle: "Device A Status vs. Device B Status",
                blocks: &[
                    ManualBlock::Heading("Device A — Observed LoRa Sender Status"),
                    ManualBlock::Paragraph(
                        "Device A only transmits when an emergency button is pressed—it does NOT broadcast periodic heartbeats. Therefore, the dashboard never guesses that Device A is 'Online' or 'Powered Off'. Instead, it reports strictly truthful observed states:",
                    ),
                    ManualBlock::Bullet("Not detected yet: No valid packet has been received from any Device A sender."),
                    ManualBlock::Bullet("Message received: At least one live LoRa packet arrived from this Node ID during the current session (with Last Heard time, type, Request ID, RSSI, and ACK info)."),
                    ManualBlock::Bullet("Previously detected: This Node ID exists in saved CSV history from an earlier session, with no new transmission yet in the current session."),
                    ManualBlock::Heading("Multi-Sender Support"),
                    ManualBlock::Paragraph(
                        "The registry dynamically records every valid Node ID (e.g., NODE01, NODE02, etc.) from real incoming packets. If multiple senders have been heard, click any Node ID chip in the Device A panel to inspect its telemetry.",
                    ),
                ],
            },
            ManualPage {
                subtitle: "Device B States & Radio ACK vs. Human Review",
                blocks: &[
                    ManualBlock::Heading("Device B — Verified USB Receiver States"),
                    ManualBlock::Bullet("Searching for receiver: Auto-Scan is watching USB serial ports for Device B."),
                    ManualBlock::Bullet("Receiver detected / Verifying identity: A USB port appeared and the dashboard is checking for HELLO|RESCUE_LINK|DEVICE_B|..."),
                    ManualBlock::Bullet("Connected: Device B identity is cryptographically/protocol-verified via handshake."),
                    ManualBlock::Bullet("Receiver ready: Verified Device B reported that its SX1278 LoRa radio is initialized and listening."),
                    ManualBlock::Bullet("Disconnected / Connection error: USB port closed, unplugged, busy, or failed verification."),
                    ManualBlock::Heading("Four Distinct Events — Never Confuse Them"),
                    ManualBlock::Bullet("1. Device B Connected (USB): Laptop can talk to Device B over USB."),
                    ManualBlock::Bullet("2. LoRa Packet Received: Device B decoded a valid REQ packet from Device A."),
                    ManualBlock::Bullet("3. Radio ACK Sent: Device B transmitted ACK|<DEV>|<REQ_ID> back to Device A over LoRa."),
                    ManualBlock::Bullet("4. Human Reviewed: A human operator clicked 'Mark as Reviewed' on the dashboard."),
                    ManualBlock::Warning(
                        "A radio ACK only proves the radio link between Device A and Device B succeeded. It does NOT mean a rescue team has seen the alert or dispatched help.",
                    ),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 8
    // =========================================================================
    ManualChapter {
        number: 8,
        short_title: "8. Troubleshooting",
        title: "Chapter 8 — Troubleshooting",
        pages: &[
            ManualPage {
                subtitle: "USB, Serial Port & Receiver Issues",
                blocks: &[
                    ManualBlock::Heading("Receiver Not Detected"),
                    ManualBlock::Bullet("Verify you are using a data-capable USB cable (not a charge-only cable) and try another USB port."),
                    ManualBlock::Bullet("Confirm Linux sees the adapter: run `ls /dev/ttyUSB* /dev/ttyACM*` in a terminal."),
                    ManualBlock::Bullet("On the Devices Panel, click Refresh or ensure Auto-Scan is ON."),
                    ManualBlock::Heading("USB Connection Failure / Permission Denied"),
                    ManualBlock::Bullet("Add your Linux user to the serial group: `sudo usermod -aG dialout $USER` (Ubuntu/Debian/Fedora) or `sudo usermod -aG uucp $USER` (Arch Linux), then log out and back in."),
                    ManualBlock::Bullet("If verification fails, ensure Device B is running RESCUE-LINK receiver firmware that replies to `HOST|RESCUE_LINK|DASHBOARD|1` with `HELLO|RESCUE_LINK|DEVICE_B|1`."),
                    ManualBlock::Heading("Serial Port Busy"),
                    ManualBlock::Bullet("Close any other monitor or flasher holding the port (`espflash monitor`, `minicom`, `screen`, Arduino IDE) and reconnect."),
                ],
            },
            ManualPage {
                subtitle: "LoRa, RSSI, Duplicates & Performance Issues",
                blocks: &[
                    ManualBlock::Heading("No Incoming Requests / LoRa Communication Failure"),
                    ManualBlock::Bullet("Confirm Device B shows 'Receiver ready' (not just Searching or Disconnected) and remember Device B firmware is still under development."),
                    ManualBlock::Bullet("Verify Device A and Device B share exact LoRa settings: 433.000 MHz, SF9, BW 125 kHz, CR 4/5, Sync Word 0x12, Preamble 8, CRC ON."),
                    ManualBlock::Bullet("Check antennas are securely attached to the SMA connectors before transmitting (never transmit without an antenna)."),
                    ManualBlock::Heading("Missing RSSI or Repeated Requests"),
                    ManualBlock::Bullet("Missing RSSI ('Unavailable'): Normal if Device B sends the 4-field REQ format without a trailing |<RSSI>."),
                    ManualBlock::Bullet("Repeated requests: Device A retries up to 3 times if no radio ACK returns; the dashboard automatically deduplicates identical Request IDs."),
                    ManualBlock::Heading("Dashboard Lag or Startup Failure"),
                    ManualBlock::Bullet("Click LOW in the top-right Quality selector (disables shadows/MSAA) and enable Reduced Motion in this manual if desired."),
                    ManualBlock::Bullet("Always run the release build (`cargo run --release`) and ensure Vulkan/Wayland/X11 system libraries are installed."),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 9
    // =========================================================================
    ManualChapter {
        number: 9,
        short_title: "9. Technical Info",
        title: "Chapter 9 — Technical Information",
        pages: &[
            ManualPage {
                subtitle: "Hardware, Radio & Serial Protocol Specs",
                blocks: &[
                    ManualBlock::Heading("Hardware Components"),
                    ManualBlock::Bullet("MCU (Device A & B): ESP32-WROOM-32  |  Radio: Ai-Thinker Ra-02 (SX1278 LoRa)."),
                    ManualBlock::Bullet("Device A Wiring (Completed): SPI3 SCK=18, MOSI=23, MISO=19, NSS=5, RST=14, DIO0=26; SOS Button=GPIO32, Medical Button=GPIO33; Red LED=GPIO25, Green LED=GPIO27."),
                    ManualBlock::Heading("LoRa Radio Configuration (Source: rescue-link-device-a/src/radio.rs)"),
                    ManualBlock::Code(
                        "  Frequency : 433,000,000 Hz (433.000 MHz)   |  Spreading Factor : SF9\n  Bandwidth : 125,000 Hz (125 kHz)           |  Coding Rate      : 4/5\n  Sync Word : 0x12 (private)                 |  Preamble / CRC   : 8 symbols, CRC ON\n  Max Size  : 60 bytes                       |  Device A TX Pwr  : 10 dBm (PA_BOOST)",
                    ),
                    ManualBlock::Heading("USB Serial Protocol (115200 baud, 8N1, LF/CRLF)"),
                    ManualBlock::Code(
                        "  Dashboard -> Device B : HOST|RESCUE_LINK|DASHBOARD|1\n  Device B  -> Dashboard: HELLO|RESCUE_LINK|DEVICE_B|1[|<FW_VER>]\n  Device B  -> Dashboard: STATUS|DEVICE_B|READY[|<details>]\n  Device B  -> Dashboard: HEARTBEAT|DEVICE_B[|<info>]\n  Device B  -> Dashboard: REQ|<DEVICE_ID>|<REQUEST_ID>|<SOS|MEDICAL>[|<RSSI>]\n  Device B  -> Dashboard: ACK_SENT|<DEVICE_ID>|<REQUEST_ID>|OK|FAILED",
                    ),
                ],
            },
            ManualPage {
                subtitle: "Project Structure, Dependencies & Implementation Status",
                blocks: &[
                    ManualBlock::Heading("Project Folder Structure"),
                    ManualBlock::Code(
                        "  rescue-link/\n  ├── dashboard/             # Rust + Bevy 3D monitoring station (Implemented)\n  ├── rescue-link-device-a/  # ESP32 + SX1278 transmitter firmware (Completed)\n  ├── rescue-link-device-b/  # Reserved for Device B receiver (Under Development)\n  └── docs/                  # protocol.md & USER_MANUAL.md",
                    ),
                    ManualBlock::Heading("Software Dependencies"),
                    ManualBlock::Bullet("Dashboard: Rust 2021, bevy = 0.20.1, serialport 4, csv 1, chrono 0.4."),
                    ManualBlock::Bullet("Device A Firmware: Rust 1.77+, esp-idf-hal 0.45.2, esp-idf-sys 0.36.1, anyhow 1."),
                    ManualBlock::Note(
                        "Incomplete Feature Notice: Device B firmware in rescue-link-device-b/ has not been implemented yet. Its handshake and forwarding contract is documented in docs/protocol.md and verified in software tests via virtual PTYs, but end-to-end physical hardware testing remains pending.",
                    ),
                ],
            },
        ],
    },
    // =========================================================================
    // CHAPTER 10
    // =========================================================================
    ManualChapter {
        number: 10,
        short_title: "10. Safety & Limits",
        title: "Chapter 10 — Safety and Limitations",
        pages: &[
            ManualPage {
                subtitle: "Important Prototype & Life-Safety Disclaimers",
                blocks: &[
                    ManualBlock::Warning(
                        "RESCUE-LINK is a student and hackathon prototype built for education and technical demonstration. It is NOT a certified emergency dispatch, medical, or life-safety system.",
                    ),
                    ManualBlock::Heading("Key Operational Limitations"),
                    ManualBlock::Bullet("Never use RESCUE-LINK as the sole means of requesting emergency assistance. Always contact official emergency services (such as 100/102/112/911) and carry certified communication gear."),
                    ManualBlock::Bullet("Radio coverage depends heavily on terrain, buildings, antenna orientation, battery voltage, and 433 MHz interference. Real-world range must be field-tested in your actual operating environment."),
                    ManualBlock::Bullet("LoRa packets in this prototype are plain ASCII and unencrypted."),
                    ManualBlock::Bullet("A radio ACK from Device B only confirms that the receiver hardware decoded the packet—it does NOT prove a human operator noticed the alert or that rescuers are on the way."),
                    ManualBlock::Bullet("Verify local telecommunications regulations before transmitting on 433 MHz or any other ISM band."),
                ],
            },
        ],
    },
];

pub fn total_pages_in_chapter(chapter_idx: usize) -> usize {
    MANUAL_CHAPTERS
        .get(chapter_idx)
        .map(|c| c.pages.len())
        .unwrap_or(1)
}

pub fn clamp_manual_location(chapter_idx: usize, page_idx: usize) -> (usize, usize) {
    let ch = chapter_idx.min(MANUAL_CHAPTERS.len().saturating_sub(1));
    let pg = page_idx.min(total_pages_in_chapter(ch).saturating_sub(1));
    (ch, pg)
}

pub fn global_page_number(chapter_idx: usize, page_idx: usize) -> (usize, usize) {
    let mut before = 0usize;
    let mut total = 0usize;
    for (idx, ch) in MANUAL_CHAPTERS.iter().enumerate() {
        if idx < chapter_idx {
            before += ch.pages.len();
        }
        total += ch.pages.len();
    }
    (before + page_idx + 1, total)
}

pub fn next_location(chapter_idx: usize, page_idx: usize) -> Option<(usize, usize)> {
    let (ch, pg) = clamp_manual_location(chapter_idx, page_idx);
    if pg + 1 < MANUAL_CHAPTERS[ch].pages.len() {
        Some((ch, pg + 1))
    } else if ch + 1 < MANUAL_CHAPTERS.len() {
        Some((ch + 1, 0))
    } else {
        None
    }
}

pub fn prev_location(chapter_idx: usize, page_idx: usize) -> Option<(usize, usize)> {
    let (ch, pg) = clamp_manual_location(chapter_idx, page_idx);
    if pg > 0 {
        Some((ch, pg - 1))
    } else if ch > 0 {
        let prev_ch = ch - 1;
        let last_pg = MANUAL_CHAPTERS[prev_ch].pages.len().saturating_sub(1);
        Some((prev_ch, last_pg))
    } else {
        None
    }
}

fn block_text(block: &ManualBlock) -> &'static str {
    match block {
        ManualBlock::Heading(t)
        | ManualBlock::Paragraph(t)
        | ManualBlock::Bullet(t)
        | ManualBlock::Code(t)
        | ManualBlock::Note(t)
        | ManualBlock::Warning(t) => t,
    }
}

/// Full-text case-insensitive search across all 10 chapters and pages of the manual.
pub fn search_manual(query: &str) -> Vec<ManualSearchMatch> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    for (c_idx, chapter) in MANUAL_CHAPTERS.iter().enumerate() {
        for (p_idx, page) in chapter.pages.iter().enumerate() {
            let mut found_snippet: Option<String> = None;

            if chapter.title.to_ascii_lowercase().contains(&needle)
                || page.subtitle.to_ascii_lowercase().contains(&needle)
            {
                found_snippet = Some(page.subtitle.to_string());
            } else {
                for block in page.blocks {
                    let text = block_text(block);
                    if text.to_ascii_lowercase().contains(&needle) {
                        let single_line = text.replace('\n', " ");
                        let snippet: String = single_line.chars().take(105).collect();
                        found_snippet = Some(if single_line.chars().count() > 105 {
                            format!("{snippet}...")
                        } else {
                            snippet
                        });
                        break;
                    }
                }
            }

            if let Some(snippet) = found_snippet {
                matches.push(ManualSearchMatch {
                    chapter_idx: c_idx,
                    page_idx: p_idx,
                    chapter_number: chapter.number,
                    chapter_title: chapter.short_title,
                    page_subtitle: page.subtitle,
                    snippet,
                });
            }
        }
    }

    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_has_all_ten_chapters_and_navigates_cleanly() {
        assert_eq!(MANUAL_CHAPTERS.len(), 10);
        for (idx, ch) in MANUAL_CHAPTERS.iter().enumerate() {
            assert_eq!(ch.number, idx + 1);
            assert!(!ch.pages.is_empty());
        }

        assert_eq!(prev_location(0, 0), None);
        let next = next_location(0, 0).expect("should advance from ch 1 pg 1");
        assert_eq!(next, (0, 1));
        assert_eq!(prev_location(next.0, next.1), Some((0, 0)));

        let last_ch = MANUAL_CHAPTERS.len() - 1;
        let last_pg = MANUAL_CHAPTERS[last_ch].pages.len() - 1;
        assert_eq!(next_location(last_ch, last_pg), None);
    }

    #[test]
    fn manual_search_finds_troubleshooting_and_protocol_topics() {
        let rssi_hits = search_manual("RSSI");
        assert!(!rssi_hits.is_empty());
        assert!(rssi_hits.iter().any(|m| m.chapter_number == 5));

        let handshake_hits = search_manual("HELLO|RESCUE_LINK|DEVICE_B");
        assert!(!handshake_hits.is_empty());
        assert!(handshake_hits.iter().any(|m| m.chapter_number == 4 || m.chapter_number == 9));

        assert!(search_manual("   ").is_empty());
        assert!(search_manual("nonexistent_xyz_token_999").is_empty());
    }
}
