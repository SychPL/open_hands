#include "open_hands/protocol.h"

#include <stdarg.h>
#include <stdio.h>
#include <string.h>

namespace open_hands {
namespace proto {

uint16_t crc16(const uint8_t* data, size_t len) {
    uint16_t crc = 0xFFFF;
    for (size_t i = 0; i < len; i++) {
        crc ^= static_cast<uint16_t>(data[i]) << 8;
        for (int b = 0; b < 8; b++) {
            crc = (crc & 0x8000) ? static_cast<uint16_t>((crc << 1) ^ 0x1021) : static_cast<uint16_t>(crc << 1);
        }
    }
    return crc;
}

size_t cobs_encode(const uint8_t* src, size_t len, uint8_t* dst, size_t cap) {
    if (cap == 0) {
        return 0;
    }
    size_t code_idx = 0;
    size_t out = 1;
    uint8_t code = 1;
    for (size_t i = 0; i < len; i++) {
        if (src[i] == 0) {
            if (out >= cap) return 0;
            dst[code_idx] = code;
            code_idx = out++;
            code = 1;
        } else {
            if (out >= cap) return 0;
            dst[out++] = src[i];
            if (++code == 0xFF) {
                if (out >= cap) return 0;
                dst[code_idx] = code;
                code_idx = out++;
                code = 1;
            }
        }
    }
    dst[code_idx] = code;
    return out;
}

bool cobs_decode(const uint8_t* src, size_t len, uint8_t* dst, size_t cap, size_t* out_len) {
    size_t i = 0;
    size_t out = 0;
    while (i < len) {
        const size_t code = src[i];
        if (code == 0) return false;
        i++;
        const size_t end = i + code - 1;
        if (end > len) return false;
        for (; i < end; i++) {
            if (src[i] == 0 || out >= cap) return false;
            dst[out++] = src[i];
        }
        if (code != 0xFF && i < len) {
            if (out >= cap) return false;
            dst[out++] = 0;
        }
    }
    *out_len = out;
    return true;
}

static uint16_t rd16(const uint8_t* p) { return static_cast<uint16_t>(p[0] | (p[1] << 8)); }

FrameError parse_frame(const uint8_t* raw, size_t len, Frame* out) {
    if (len < kHeaderLen + kCrcLen) return FrameError::kTooShort;
    if (len > kMaxFrame) return FrameError::kTooLong;
    const size_t body = len - kCrcLen;
    if (crc16(raw, body) != rd16(raw + body)) return FrameError::kBadCrc;
    if (raw[0] != kVersion) return FrameError::kBadVersion;
    out->kind = raw[1];
    out->session = rd16(raw + 2);
    out->seq = rd16(raw + 4);
    out->payload = raw + kHeaderLen;
    out->len = body - kHeaderLen;
    return FrameError::kNone;
}

size_t build_frame(uint8_t kind, uint16_t session, uint16_t seq, const uint8_t* payload, size_t len,
                   uint8_t* wire, size_t cap) {
    if (len > kMaxPayload) return 0;
    uint8_t raw[kMaxFrame];
    raw[0] = kVersion;
    raw[1] = kind;
    raw[2] = static_cast<uint8_t>(session);
    raw[3] = static_cast<uint8_t>(session >> 8);
    raw[4] = static_cast<uint8_t>(seq);
    raw[5] = static_cast<uint8_t>(seq >> 8);
    if (len) memcpy(raw + kHeaderLen, payload, len);
    const size_t body = kHeaderLen + len;
    const uint16_t crc = crc16(raw, body);
    raw[body] = static_cast<uint8_t>(crc);
    raw[body + 1] = static_cast<uint8_t>(crc >> 8);
    if (cap == 0) return 0;
    const size_t n = cobs_encode(raw, body + kCrcLen, wire, cap - 1);
    if (n == 0) return 0;
    wire[n] = 0x00;
    return n + 1;
}

Decoder::Result Decoder::push(uint8_t byte, Frame* frame, FrameError* err) {
    if (byte != 0x00) {
        if (len_ < kMaxWire) {
            buf_[len_++] = byte;
        } else {
            overflow_ = true;
        }
        return Result::kNone;
    }
    const size_t len = len_;
    const bool overflow = overflow_;
    len_ = 0;
    overflow_ = false;
    if (overflow) {
        *err = FrameError::kTooLong;
        return Result::kError;
    }
    if (len == 0) return Result::kNone;  // stray delimiter
    size_t n = 0;
    if (!cobs_decode(buf_, len, raw_, sizeof raw_, &n)) {
        *err = FrameError::kBadCobs;
        return Result::kError;
    }
    *err = parse_frame(raw_, n, frame);
    return *err == FrameError::kNone ? Result::kFrame : Result::kError;
}

namespace {

struct Reader {
    const uint8_t* p;
    size_t i;
    uint8_t u8() { return p[i++]; }
    int8_t i8() { return static_cast<int8_t>(p[i++]); }
    uint16_t u16() {
        const uint16_t v = rd16(p + i);
        i += 2;
        return v;
    }
    int16_t i16() { return static_cast<int16_t>(u16()); }
    uint32_t u32() {
        const uint32_t v = rd16(p + i) | (static_cast<uint32_t>(rd16(p + i + 2)) << 16);
        i += 4;
        return v;
    }
};

// Exact payload length of fixed-size requests; -1 for an unknown code. TYPE: minimum 3,
// OTA_DATA: minimum 5.
int payload_len(uint8_t c) {
    switch (c) {
        case code::kHello: return 5;
        case code::kPing:
        case code::kStatus:
        case code::kAbort:
        case code::kReleaseAll: return 0;
        case code::kMoveAbs:
        case code::kMoveRel: return 4;
        case code::kButtons: return 1;
        case code::kClick: return 6;
        case code::kWheel: return 5;
        case code::kDrag: return 17;
        case code::kKeys: return 7;
        case code::kTap: return 4;
        case code::kType: return 3;
        case code::kConsumer: return 5;
        case code::kOtaBegin: return 36;
        case code::kOtaData: return 5;
        case code::kOtaCommit: return 32;
        case code::kOtaEnd:
        case code::kOtaAbort: return 0;
        default: return -1;
    }
}

bool in(uint32_t v, uint32_t lo, uint32_t hi) { return v >= lo && v <= hi; }

}  // namespace

bool is_action(uint8_t c) {
    return (c >= code::kMoveAbs && c <= code::kDrag) || (c >= code::kKeys && c <= code::kConsumer);
}

Status parse_command(uint8_t c, const uint8_t* p, size_t len, Command* out) {
    const int want = payload_len(c);
    if (want < 0) return Status::kUnknownCmd;
    if (c == code::kType) {
        if (len < 3 || len != 3 + 2u * p[2]) return Status::kBadArgs;
    } else if (c == code::kOtaData) {
        if (len < 5 || len > 4 + kOtaChunkMax) return Status::kBadArgs;
    } else if (len != static_cast<size_t>(want)) {
        return Status::kBadArgs;
    }
    Reader r{p, 0};
    Command cmd;
    memset(&cmd, 0, sizeof cmd);
    cmd.code = c;
    bool ok = true;
    switch (c) {
        case code::kHello: {
            auto& h = cmd.u.hello;
            h.proto_min = r.u8();
            h.proto_max = r.u8();
            h.wd_ms = r.u16();
            h.flags = r.u8();
            ok = h.proto_min <= h.proto_max && in(h.wd_ms, 500, 10000);
            break;
        }
        case code::kPing:
        case code::kStatus:
        case code::kAbort:
        case code::kReleaseAll: break;
        case code::kMoveAbs:
            cmd.u.move_abs.x = r.u16();
            cmd.u.move_abs.y = r.u16();
            ok = cmd.u.move_abs.x <= kHidMax && cmd.u.move_abs.y <= kHidMax;
            break;
        case code::kMoveRel:
            cmd.u.move_rel.dx = r.i16();
            cmd.u.move_rel.dy = r.i16();
            ok = cmd.u.move_rel.dx != INT16_MIN && cmd.u.move_rel.dy != INT16_MIN;
            break;
        case code::kButtons:
            cmd.u.buttons.mask = r.u8();
            ok = cmd.u.buttons.mask <= 0x1F;
            break;
        case code::kClick: {
            auto& k = cmd.u.click;
            k.button = r.u8();
            k.count = r.u8();
            k.hold_ms = r.u16();
            k.gap_ms = r.u16();
            ok = in(k.button, 1, 5) && in(k.count, 1, 3) && in(k.hold_ms, 1, 2000) && in(k.gap_ms, 1, 2000);
            break;
        }
        case code::kWheel: {
            auto& w = cmd.u.wheel;
            w.v = r.i8();
            w.h = r.i8();
            w.count = r.u8();
            w.interval_ms = r.u16();
            ok = w.v != INT8_MIN && w.h != INT8_MIN && in(w.count, 1, 50) && in(w.interval_ms, 1, 1000);
            break;
        }
        case code::kDrag: {
            auto& d = cmd.u.drag;
            d.button = r.u8();
            d.x0 = r.u16();
            d.y0 = r.u16();
            d.x1 = r.u16();
            d.y1 = r.u16();
            d.steps = r.u16();
            d.duration_ms = r.u16();
            d.pre_ms = r.u16();
            d.post_ms = r.u16();
            ok = in(d.button, 1, 5) && d.x0 <= kHidMax && d.y0 <= kHidMax && d.x1 <= kHidMax && d.y1 <= kHidMax &&
                 in(d.steps, 1, 1000) && d.duration_ms <= 10000 && d.pre_ms <= 2000 && d.post_ms <= 2000;
            break;
        }
        case code::kKeys:
            cmd.u.keys.mods = r.u8();
            for (auto& k : cmd.u.keys.keys) k = r.u8();
            break;
        case code::kTap:
            cmd.u.tap.mods = r.u8();
            cmd.u.tap.key = r.u8();
            cmd.u.tap.hold_ms = r.u16();
            ok = in(cmd.u.tap.hold_ms, 1, 2000);
            break;
        case code::kType: {
            auto& t = cmd.u.type;
            t.per_key_ms = r.u16();
            t.n = r.u8();
            ok = in(t.per_key_ms, 2, 200) && in(t.n, 1, kTypeMaxPairs);
            for (size_t i = 0; ok && i < t.n; i++) {
                t.pairs[i][0] = r.u8();
                t.pairs[i][1] = r.u8();
            }
            break;
        }
        case code::kConsumer: {
            auto& k = cmd.u.consumer;
            k.usage = r.u16();
            k.count = r.u8();
            k.hold_ms = r.u16();
            ok = in(k.usage, 1, kConsumerMax) && in(k.count, 1, 50) && in(k.hold_ms, 1, 2000);
            break;
        }
        case code::kOtaBegin:
            cmd.u.ota_begin.size = r.u32();
            memcpy(cmd.u.ota_begin.sha256, p + 4, 32);
            ok = cmd.u.ota_begin.size >= 1;
            break;
        case code::kOtaData:
            cmd.u.ota_data.offset = r.u32();
            cmd.u.ota_data.n = static_cast<uint8_t>(len - 4);
            memcpy(cmd.u.ota_data.data, p + 4, len - 4);
            break;
        case code::kOtaCommit: memcpy(cmd.u.ota_commit.digest, p, 32); break;
        case code::kOtaEnd:
        case code::kOtaAbort: break;
        default: return Status::kUnknownCmd;
    }
    if (!ok) return Status::kBadArgs;
    *out = cmd;
    return Status::kOk;
}

uint32_t estimated_ms(const Command& c) {
    switch (c.code) {
        case code::kMoveAbs:
        case code::kButtons:
        case code::kKeys: return 1;
        case code::kMoveRel: {
            const int dx = c.u.move_rel.dx < 0 ? -c.u.move_rel.dx : c.u.move_rel.dx;
            const int dy = c.u.move_rel.dy < 0 ? -c.u.move_rel.dy : c.u.move_rel.dy;
            const uint32_t m = static_cast<uint32_t>(dx > dy ? dx : dy);
            const uint32_t chunks = (m + 126) / 127;
            return (chunks ? chunks : 1) * 8;
        }
        case code::kClick: return c.u.click.count * (static_cast<uint32_t>(c.u.click.hold_ms) + c.u.click.gap_ms);
        case code::kWheel: return static_cast<uint32_t>(c.u.wheel.count) * c.u.wheel.interval_ms;
        case code::kDrag:
            return static_cast<uint32_t>(c.u.drag.pre_ms) + c.u.drag.duration_ms + c.u.drag.post_ms;
        case code::kTap: return c.u.tap.hold_ms;
        case code::kType: return static_cast<uint32_t>(c.u.type.n) * c.u.type.per_key_ms;
        case code::kConsumer: return static_cast<uint32_t>(c.u.consumer.count) * 2 * c.u.consumer.hold_ms;
        case code::kOtaBegin:
        case code::kOtaData:
        case code::kOtaCommit:
        case code::kOtaAbort: return 500;  // flash work (a sector erase within a chunk)
        case code::kOtaEnd: return 1000;    // the image check
        default: return 0;
    }
}

namespace {

struct Out {
    char* buf;
    size_t cap;
    size_t len;
    void add(const char* fmt, ...) {
        if (cap == 0 || len >= cap - 1) return;
        va_list ap;
        va_start(ap, fmt);
        const int n = vsnprintf(buf + len, cap - len, fmt, ap);
        va_end(ap);
        if (n > 0) len = (len + n < cap - 1) ? len + n : cap - 1;
    }
};

}  // namespace

size_t describe(const Command& c, char* buf, size_t cap) {
    Out o{buf, cap, 0};
    if (cap) buf[0] = 0;
    const auto& u = c.u;
    switch (c.code) {
        case code::kHello:
            o.add("hello min=%u max=%u wd=%u flags=%u", u.hello.proto_min, u.hello.proto_max, u.hello.wd_ms,
                  u.hello.flags);
            break;
        case code::kPing: o.add("ping"); break;
        case code::kStatus: o.add("status"); break;
        case code::kAbort: o.add("abort"); break;
        case code::kReleaseAll: o.add("release_all"); break;
        case code::kMoveAbs: o.add("move_abs x=%u y=%u", u.move_abs.x, u.move_abs.y); break;
        case code::kMoveRel: o.add("move_rel dx=%d dy=%d", u.move_rel.dx, u.move_rel.dy); break;
        case code::kButtons: o.add("buttons mask=%u", u.buttons.mask); break;
        case code::kClick:
            o.add("click button=%u count=%u hold=%u gap=%u", u.click.button, u.click.count, u.click.hold_ms,
                  u.click.gap_ms);
            break;
        case code::kWheel:
            o.add("wheel v=%d h=%d count=%u interval=%u", u.wheel.v, u.wheel.h, u.wheel.count, u.wheel.interval_ms);
            break;
        case code::kDrag:
            o.add("drag button=%u x0=%u y0=%u x1=%u y1=%u steps=%u duration=%u pre=%u post=%u", u.drag.button,
                  u.drag.x0, u.drag.y0, u.drag.x1, u.drag.y1, u.drag.steps, u.drag.duration_ms, u.drag.pre_ms,
                  u.drag.post_ms);
            break;
        case code::kKeys:
            o.add("keys mods=%u keys=%u,%u,%u,%u,%u,%u", u.keys.mods, u.keys.keys[0], u.keys.keys[1], u.keys.keys[2],
                  u.keys.keys[3], u.keys.keys[4], u.keys.keys[5]);
            break;
        case code::kTap: o.add("tap mods=%u key=%u hold=%u", u.tap.mods, u.tap.key, u.tap.hold_ms); break;
        case code::kType:
            o.add("type per_key=%u n=%u pairs=", u.type.per_key_ms, u.type.n);
            for (size_t i = 0; i < u.type.n; i++) {
                o.add(i ? ",%u:%u" : "%u:%u", u.type.pairs[i][0], u.type.pairs[i][1]);
            }
            break;
        case code::kConsumer:
            o.add("consumer usage=%u count=%u hold=%u", u.consumer.usage, u.consumer.count, u.consumer.hold_ms);
            break;
        case code::kOtaBegin:
            o.add("ota_begin size=%lu digest=", static_cast<unsigned long>(u.ota_begin.size));
            for (uint8_t b : u.ota_begin.sha256) o.add("%02x", b);
            break;
        case code::kOtaData:
            o.add("ota_data offset=%lu n=%u", static_cast<unsigned long>(u.ota_data.offset), u.ota_data.n);
            break;
        case code::kOtaEnd: o.add("ota_end"); break;
        case code::kOtaCommit:
            o.add("ota_commit digest=");
            for (uint8_t b : u.ota_commit.digest) o.add("%02x", b);
            break;
        case code::kOtaAbort: o.add("ota_abort"); break;
        default: o.add("unknown code=%u", c.code); break;
    }
    return o.len;
}

namespace {

struct Writer {
    uint8_t* p;
    size_t i;
    void u8(uint8_t v) { p[i++] = v; }
    void u16(uint16_t v) {
        u8(static_cast<uint8_t>(v));
        u8(static_cast<uint8_t>(v >> 8));
    }
    void u32(uint32_t v) {
        u16(static_cast<uint16_t>(v));
        u16(static_cast<uint16_t>(v >> 16));
    }
    void bytes(const uint8_t* b, size_t n) {
        memcpy(p + i, b, n);
        i += n;
    }
};

}  // namespace

size_t encode_hello_info(const HelloInfo& h, uint8_t out[kHelloInfoLen]) {
    Writer w{out, 0};
    w.u8(h.proto);
    w.bytes(h.fw, 3);
    w.u32(h.caps);
    w.bytes(h.mac, 6);
    w.u16(h.max_payload);
    w.u8(h.armed ? 1 : 0);
    w.u32(h.boot_id);
    w.u16(h.session);
    w.u8(h.reset_reason);
    return w.i;
}

size_t encode_status_info(const StatusInfo& s, uint8_t out[kStatusInfoLen]) {
    Writer w{out, 0};
    w.u8(s.armed ? 1 : 0);
    w.u8(s.buttons);
    w.u8(s.mods);
    w.bytes(s.keys, 6);
    w.u8(s.kbd_leds);
    w.u8(s.usb);
    w.u16(s.slot_seq);
    w.u8(s.slot_state);
    w.u8(s.slot_status);
    w.u8(s.last_evt);
    w.u32(s.uptime_ms);
    w.u32(s.boot_id);
    w.u8(s.reset_reason);
    return w.i;
}

size_t build_reply(uint8_t cmd, Status st, bool duplicate, const uint8_t* data, size_t len, uint16_t session,
                   uint16_t seq, uint8_t* wire, size_t cap) {
    if (len > kMaxPayload - 2) return 0;
    uint8_t payload[kMaxPayload];
    payload[0] = static_cast<uint8_t>(st);
    payload[1] = duplicate ? kFlagDuplicate : 0;
    if (len) memcpy(payload + 2, data, len);
    return build_frame(static_cast<uint8_t>(code::kReply | cmd), session, seq, payload, len + 2, wire, cap);
}

size_t build_event(uint8_t kind, const uint8_t* data, size_t len, uint16_t session, uint8_t* wire, size_t cap) {
    return build_frame(kind, session, 0, data, len, wire, cap);
}

}  // namespace proto
}  // namespace open_hands
