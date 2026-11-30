// USB composite device: CDC-ACM (control channel) + one HID interface with report IDs
// 1 absolute X/Y, 2 relative mouse with buttons/wheel/pan, 3 keyboard, 4 Consumer Control (SPEC 5.2).
#pragma once

#include <stddef.h>
#include <stdint.h>

#include <atomic>

namespace open_hands {
namespace usb {

// Installs TinyUSB with the open_hands descriptors. `on_rx` gets CDC bytes (TinyUSB task).
void init(void (*on_rx)(const uint8_t* data, size_t len));

bool mounted();
bool suspended();
bool ready();  // mounted && !suspended
bool dtr();
uint8_t kbd_leds();

// USB epoch: bumped on every attach, detach and suspend (TinyUSB task). Until a neutral
// sequence has been sent in the current epoch, action reports are refused (kNotReady), so
// the first report after mount/resume is always neutral (SPEC 5.4).
uint32_t epoch();
void set_neutral_epoch(uint32_t e);
bool neutral_pending();

// Writes a whole frame to CDC (thread-safe). Returns false when no host listens.
bool cdc_write(const uint8_t* data, size_t len);

enum class Send : uint8_t { kOk, kNotReady, kCancelled };

// Each report waits for the endpoint (tud_hid_ready) and then for its completion callback,
// so kOk means the USB host received it. While waiting, `cancel_gen` != `gen` cancels
// (pass nullptr for reports that must not be cancelled, e.g. the neutral sequence).
Send send_abs(uint16_t x, uint16_t y, const std::atomic<uint32_t>* cancel_gen, uint32_t gen);
Send send_rel(uint8_t buttons, int16_t dx, int16_t dy, int8_t wheel, int8_t pan,
              const std::atomic<uint32_t>* cancel_gen, uint32_t gen);
Send send_kbd(uint8_t mods, const uint8_t keys[6], const std::atomic<uint32_t>* cancel_gen, uint32_t gen);
Send send_consumer(uint16_t usage, const std::atomic<uint32_t>* cancel_gen, uint32_t gen);

}  // namespace usb
}  // namespace open_hands
