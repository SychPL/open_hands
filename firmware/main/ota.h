// Firmware update over the CDC link (SPEC 16 M12). The commands come from rx_task, the
// confirmation gesture and the timeouts from safety_task; an internal mutex serialises them.
#pragma once

#include <stddef.h>
#include <stdint.h>

#include "open_hands/protocol.h"

namespace open_hands {
namespace ota {

enum class State : uint8_t { kIdle, kTransfer, kAwait, kCommitted };

// OTA_FAILED error codes (SPEC 16 M12).
enum Err : uint8_t { kErrBegin = 1, kErrWrite = 2, kErrDigest = 3, kErrImage = 4, kErrNotPending = 6, kErrOtherImage = 7 };

struct Result {
    proto::Status status;
    bool duplicate;
    uint8_t data[32];
    uint8_t len;
};

void init();  // logs the running image and whether it waits for OTA_COMMIT
State state();
// the running image waits for OTA_COMMIT (PENDING_VERIFY): it takes only the host's check
bool unverified();

// rx_task. `digest` is the SHA-256 the image carries in its last 32 bytes.
Result begin(uint32_t size, const uint8_t digest[32], uint32_t now);
Result data(uint32_t offset, const uint8_t* bytes, uint8_t n, uint32_t now);
Result end(uint16_t session, uint16_t seq, bool boot_held, uint32_t now);
Result commit(uint16_t session, uint16_t seq, const uint8_t digest[32]);
// Drops a transfer or a waiting update (not a committed one). True when one was waiting.
bool abort();

// safety_task, every tick. Returns the EVT_OTA result to send: 1 confirmed (restart soon), 0 a
// waiting update was dropped, 2 the boot partition could not be set; -1 when nothing happened.
int tick(uint32_t now, bool pressed, bool press_edge, bool release_edge);
bool restart_due(uint32_t now);
bool blink_on(uint32_t now);  // LED while waiting for the gesture

}  // namespace ota
}  // namespace open_hands
