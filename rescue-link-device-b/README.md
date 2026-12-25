# RESCUE-LINK Device B (Rust, ESP32 + Ra-02 SX1278)

Receives REQ packets from Device A, replies with a LoRa ACK, and forwards
the request to the laptop over USB serial (115200 baud).

IMPORTANT: src/radio.rs MUST have identical LORA_FREQUENCY_HZ, SPREADING_FACTOR,
BANDWIDTH_HZ, CODING_RATE_DENOM, SYNC_WORD and PREAMBLE_LEN to Device A's.
Use a frequency that is legal in Nepal.

Build & flash:
    . $HOME/export-esp.sh
    cargo run --release        # hold BOOT if it hangs at "Connecting..."

Serial output for the dashboard (115200 baud):
    EVENT|<device>|<request id>|<SOS|MEDICAL>|<rssi>|<snr>|<dup 0/1>|<ack_sent 0/1>
    HB|<uptime seconds>|<unique requests>
