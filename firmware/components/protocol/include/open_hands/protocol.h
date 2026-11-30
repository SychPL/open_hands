// open_hands frame protocol (SPEC.md section 6) for the firmware.
// No allocation, no exceptions, no ESP-IDF dependency: the same file compiles on the
// host for tests (test/run_tests.*) against testvectors/frames_vectors.h, which the Rust
// implementation (host/proto) generates.
#pragma once

#include <stddef.h>
#include <stdint.h>

namespace open_hands {
namespace proto {

constexpr uint8_t kVersion = 0x02;
constexpr size_t kHeaderLen = 6;
constexpr size_t kCrcLen = 2;
constexpr size_t kMaxFrame = 256;
constexpr size_t kMaxPayload = kMaxFrame - kHeaderLen - kCrcLen;
constexpr size_t kMaxWire = 260;  // COBS-encoded frame + 0x00, with margin
constexpr uint16_t kHidMax = 32767;
constexpr size_t kTypeMaxPairs = 48;
constexpr size_t kOtaChunkMax = 240;  // OTA_DATA: offset u32 + data fits kMaxPayload (SPEC 16 M12)

namespace code {
constexpr uint8_t kHello = 0x01;
constexpr uint8_t kPing = 0x02;
constexpr uint8_t kStatus = 0x03;
constexpr uint8_t kAbort = 0x04;
constexpr uint8_t kReleaseAll = 0x05;
constexpr uint8_t kMoveAbs = 0x10;
constexpr uint8_t kMoveRel = 0x11;
constexpr uint8_t kButtons = 0x12;
constexpr uint8_t kClick = 0x13;
constexpr uint8_t kWheel = 0x14;
constexpr uint8_t kDrag = 0x15;
constexpr uint8_t kKeys = 0x20;
constexpr uint8_t kTap = 0x21;
constexpr uint8_t kType = 0x22;
constexpr uint8_t kConsumer = 0x23;
constexpr uint8_t kOtaBegin = 0x30;
constexpr uint8_t kOtaData = 0x31;
constexpr uint8_t kOtaEnd = 0x32;
constexpr uint8_t kOtaCommit = 0x33;
constexpr uint8_t kOtaAbort = 0x34;
constexpr uint8_t kReply = 0x80;
constexpr uint8_t kEvtKill = 0xE0;
constexpr uint8_t kEvtWatchdog = 0xE1;
constexpr uint8_t kEvtMaxHold = 0xE2;
constexpr uint8_t kEvtUsb = 0xE3;
constexpr uint8_t kEvtKbdLeds = 0xE4;
constexpr uint8_t kEvtFault = 0xE5;
constexpr uint8_t kEvtOta = 0xE6;
}  // namespace code

enum class Status : uint8_t {
    kOk = 0x00,
    kInProgress = 0x02,
    kBusy = 0x10,
    kDisarmed = 0x11,
    kAborted = 0x12,
    kBadArgs = 0x13,
    kUnknownCmd = 0x14,
    kUsbNotReady = 0x16,
    kStaleSession = 0x18,
    kSeqReuse = 0x19,
    kFault = 0x1A,
    kOtaFailed = 0x1B,
};

enum class FrameError : uint8_t { kNone = 0, kTooShort, kBadVersion, kBadCrc, kTooLong, kBadCobs };

uint16_t crc16(const uint8_t* data, size_t len);

// Returns the encoded length (always >= 1), or 0 when `cap` is too small.
size_t cobs_encode(const uint8_t* src, size_t len, uint8_t* dst, size_t cap);
// Returns false on malformed input or when `cap` is too small.
bool cobs_decode(const uint8_t* src, size_t len, uint8_t* dst, size_t cap, size_t* out_len);

struct Frame {
    uint8_t kind;
    uint16_t session;
    uint16_t seq;
    const uint8_t* payload;  // points into the buffer that was parsed
    size_t len;
};

// Parses a COBS-decoded frame (header + payload + CRC).
FrameError parse_frame(const uint8_t* raw, size_t len, Frame* out);

// Header + payload + CRC, COBS, then 0x00. Returns the wire length, 0 on error.
size_t build_frame(uint8_t kind, uint16_t session, uint16_t seq, const uint8_t* payload, size_t len,
                   uint8_t* wire, size_t cap);

// Streaming decoder. A frame longer than kMaxWire is dropped up to the next 0x00.
class Decoder {
   public:
    enum class Result : uint8_t { kNone, kFrame, kError };
    // kFrame: *frame stays valid until the next push(). kError: *err is set.
    Result push(uint8_t byte, Frame* frame, FrameError* err);

   private:
    uint8_t buf_[kMaxWire];
    uint8_t raw_[kMaxWire];
    size_t len_ = 0;
    bool overflow_ = false;
};

struct Command {
    uint8_t code;
    union {
        struct { uint8_t proto_min, proto_max; uint16_t wd_ms; uint8_t flags; } hello;
        struct { uint16_t x, y; } move_abs;
        struct { int16_t dx, dy; } move_rel;
        struct { uint8_t mask; } buttons;
        struct { uint8_t button, count; uint16_t hold_ms, gap_ms; } click;
        struct { int8_t v, h; uint8_t count; uint16_t interval_ms; } wheel;
        struct { uint8_t button; uint16_t x0, y0, x1, y1, steps, duration_ms, pre_ms, post_ms; } drag;
        struct { uint8_t mods; uint8_t keys[6]; } keys;
        struct { uint8_t mods, key; uint16_t hold_ms; } tap;
        struct { uint16_t per_key_ms; uint8_t n; uint8_t pairs[kTypeMaxPairs][2]; } type;
        struct { uint16_t usage; uint8_t count; uint16_t hold_ms; } consumer;
        struct { uint32_t size; uint8_t sha256[32]; } ota_begin;
        struct { uint32_t offset; uint8_t n; uint8_t data[kOtaChunkMax]; } ota_data;
        struct { uint8_t digest[32]; } ota_commit;
    } u;
};

// Parses and validates a request payload: kUnknownCmd for an unknown code, kBadArgs for
// a wrong length or a value outside the SPEC 5.6 limits, kOk otherwise.
Status parse_command(uint8_t code, const uint8_t* payload, size_t len, Command* out);
bool is_action(uint8_t code);
// Firmware-side duration of an action in ms (same formula as the host uses).
uint32_t estimated_ms(const Command& c);
// Canonical text form, identical to Rust Command::describe (cross-language check).
// Returns the number of chars written without the terminating NUL (truncated to cap-1).
size_t describe(const Command& c, char* out, size_t cap);

// ---- outbound (firmware -> host), SPEC 6.2-6.4

constexpr uint8_t kFlagDuplicate = 0x01;
constexpr uint32_t kCapsV1 = 0x37;  // abs, rel, keyboard, h-wheel, BOOT stop
constexpr uint32_t kCapsConsumer = 0x08;  // Consumer Control report + CONSUMER (fw 0.3.0)
constexpr uint32_t kCapsOta = 0x100;  // OTA_BEGIN..OTA_ABORT (fw 0.4.0)
constexpr uint16_t kConsumerMax = 0x3FF;
constexpr size_t kHelloInfoLen = 24;
constexpr size_t kStatusInfoLen = 25;

struct HelloInfo {
    uint8_t proto;
    uint8_t fw[3];
    uint32_t caps;
    uint8_t mac[6];
    uint16_t max_payload;
    bool armed;
    uint32_t boot_id;
    uint16_t session;
    uint8_t reset_reason;
};

struct StatusInfo {
    bool armed;
    uint8_t buttons, mods;
    uint8_t keys[6];
    uint8_t kbd_leds;
    uint8_t usb;  // b0 mounted, b1 suspended
    uint16_t slot_seq;
    uint8_t slot_state;  // 0 empty, 1 running, 2 done
    uint8_t slot_status;
    uint8_t last_evt;
    uint32_t uptime_ms;
    uint32_t boot_id;
    uint8_t reset_reason;
};

size_t encode_hello_info(const HelloInfo& h, uint8_t out[kHelloInfoLen]);
size_t encode_status_info(const StatusInfo& s, uint8_t out[kStatusInfoLen]);

// Reply frame: kind 0x80|cmd, payload status, flags, data. Returns wire length, 0 on error.
size_t build_reply(uint8_t cmd, Status st, bool duplicate, const uint8_t* data, size_t len, uint16_t session,
                   uint16_t seq, uint8_t* wire, size_t cap);
// Event frame: seq 0, current session.
size_t build_event(uint8_t kind, const uint8_t* data, size_t len, uint16_t session, uint8_t* wire, size_t cap);

}  // namespace proto
}  // namespace open_hands
