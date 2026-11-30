// open_hands device engine: sessions, action slot, execution and safety (SPEC 5.4-5.6, 6).
// The rules match the Rust simulator host/proto/src/device.rs.
#pragma once

#include <stddef.h>
#include <stdint.h>

namespace open_hands {
namespace engine {

// Creates the rx, exec and safety tasks. Call once after usb::init.
void start();

// CDC bytes from the USB stack (called in the TinyUSB task).
void on_cdc_rx(const uint8_t* data, size_t len);

}  // namespace engine
}  // namespace open_hands
