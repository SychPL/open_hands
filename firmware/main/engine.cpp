// Engine: three tasks around one locked state (SPEC 5.4).
//
//  rx_task      CDC bytes -> frames -> immediate commands answered at once; an accepted
//               action is put into the slot and the exec task is notified.
//  exec_task    the only HID writer. Runs the slot action report by report with
//               interruptible waits, sends the neutral sequence on request, replies.
//  safety_task  10 ms tick: watchdog, max hold, BOOT button, USB and DTR changes.
//               Never sends HID itself: it bumps g_cancel_gen and asks exec for neutral.
//
// Cancellation: g_cancel_gen is captured when an action is accepted; any change aborts it
// at the next report or wait. Every path that releases input goes through exec's neutral().

#include "engine.h"

#include <string.h>

#include <atomic>

#include "driver/gpio.h"
#include "esp_log.h"
#include "esp_mac.h"
#include "esp_random.h"
#include "esp_system.h"
#include "esp_task_wdt.h"
#include "esp_timer.h"
#include "open_hands/protocol.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/stream_buffer.h"
#include "freertos/task.h"
#include "sdkconfig.h"
#include "led.h"
#include "ota.h"
#include "usb_hid.h"

namespace open_hands {
namespace engine {

using namespace proto;

namespace {

const char* TAG = "engine";

enum AbortReason : uint8_t { kAbortCmd = 1, kBoot = 2, kWatchdog = 3, kMaxHold = 4, kUsb = 5, kNewSession = 6 };
constexpr uint8_t kFaultNeutral = 1;
constexpr uint8_t kFwVersion[3] = {0, 4, 0};

struct Slot {
    bool used;
    bool running;
    bool pending;  // accepted, not yet picked up by exec
    uint16_t seq, crc_p, session;
    uint32_t gen;  // g_cancel_gen at acceptance
    Command cmd;
    Status status;
    uint8_t data[2];
    uint8_t data_len;
};

struct Held {
    uint16_t id;  // 0x100+bit buttons, 0x200+bit mods, 0x300+usage keys (as in device.rs)
    uint32_t since;
};

struct State {
    bool armed;
    uint32_t boot_id;
    uint8_t reset_reason;
    uint8_t mac[6];
    uint16_t session;
    bool session_active;
    uint16_t wd_ms;
    uint32_t last_rx;
    Slot slot;
    uint8_t cancel_reason;
    // HID state as the OS sees it (written by exec only)
    uint8_t buttons, mods, keys[6];
    Held held[19];
    uint8_t held_n;
    uint8_t last_evt;
    bool fault;  // a neutral sequence failed; cleared when a person arms the board again
};

State S;
SemaphoreHandle_t g_mu;
StreamBufferHandle_t g_rx;
TaskHandle_t g_exec;
SemaphoreHandle_t g_neutral_done;
std::atomic<uint32_t> g_cancel_gen{0};
std::atomic<bool> g_neutral_req{false};
std::atomic<bool> g_neutral_ok{true};  // result of the last neutral, read by cancel_and_wait

struct Lock {
    Lock() { xSemaphoreTake(g_mu, portMAX_DELAY); }
    ~Lock() { xSemaphoreGive(g_mu); }
};

uint32_t now_ms() { return static_cast<uint32_t>(esp_timer_get_time() / 1000); }

bool kbd_held() {
    if (S.mods) return true;
    for (uint8_t k : S.keys)
        if (k) return true;
    return false;
}

bool held_any() { return S.buttons || kbd_held(); }

// Recompute held inputs; inputs that stay held keep their press time (max hold, SPEC 5.5).
void update_held(uint32_t now) {
    Held next[19];
    uint8_t n = 0;
    auto keep = [&](uint16_t id) {
        uint32_t since = now;
        for (uint8_t i = 0; i < S.held_n; i++)
            if (S.held[i].id == id) since = S.held[i].since;
        next[n++] = {id, since};
    };
    for (int b = 0; b < 5; b++)
        if (S.buttons & (1 << b)) keep(0x100 + b);
    for (int b = 0; b < 8; b++)
        if (S.mods & (1 << b)) keep(0x200 + b);
    for (uint8_t k : S.keys)
        if (k) keep(0x300 + k);
    memcpy(S.held, next, sizeof(Held) * n);
    S.held_n = n;
}

uint32_t longest_hold(uint32_t now) {
    uint32_t longest = 0;
    for (uint8_t i = 0; i < S.held_n; i++) {
        const uint32_t t = now - S.held[i].since;  // wrap-safe
        if (t > longest) longest = t;
    }
    return longest;
}

// ---- output helpers (call without holding the lock)

void send_reply(uint8_t cmd, Status st, bool dup, const uint8_t* data, size_t len, uint16_t session, uint16_t seq) {
    uint8_t wire[kMaxWire];
    const size_t n = build_reply(cmd, st, dup, data, len, session, seq, wire, sizeof wire);
    if (n) usb::cdc_write(wire, n);
}

struct PendingEvent {
    uint8_t kind;
    uint8_t data[2];
    uint8_t len;
    uint16_t session;
};

// Records an event under the lock; the caller sends it after unlocking.
PendingEvent make_event(uint8_t kind, uint8_t a, int b = -1) {
    S.last_evt = kind;
    PendingEvent e{kind, {a, static_cast<uint8_t>(b < 0 ? 0 : b)}, static_cast<uint8_t>(b < 0 ? 1 : 2), S.session};
    return e;
}

void send_event(const PendingEvent& e) {
    uint8_t wire[kMaxWire];
    const size_t n = build_event(e.kind, e.data, e.len, e.session, wire, sizeof wire);
    if (n) usb::cdc_write(wire, n);
}

// Ask exec to abort the running action and send the neutral sequence. Hold the lock.
void request_cancel(uint8_t reason) {
    S.cancel_reason = reason;
    g_cancel_gen.fetch_add(1);
    g_neutral_req.store(true);
    xTaskNotifyGive(g_exec);
}

// request_cancel + wait until exec has sent the neutral sequence (or 100 ms -> fault).
// Call WITHOUT the lock.
bool cancel_and_wait(uint8_t reason) {
    xSemaphoreTake(g_neutral_done, 0);  // drop a stale confirmation
    {
        Lock l;
        request_cancel(reason);
    }
    // a failed neutral (USB ready but the report did not go out) is not a confirmation
    return xSemaphoreTake(g_neutral_done, pdMS_TO_TICKS(100)) == pdTRUE && g_neutral_ok.load();
}

// ---- exec task

struct Run {
    uint32_t gen;
};

bool alive(const Run& r) { return g_cancel_gen.load() == r.gen; }

// Interruptible wait in slices, feeding the task watchdog.
bool wait(const Run& r, uint32_t ms) {
    const uint32_t start = now_ms();
    while (alive(r)) {
        const uint32_t elapsed = now_ms() - start;
        if (elapsed >= ms) return true;
        uint32_t slice = ms - elapsed;
        if (slice > 50) slice = 50;
        ulTaskNotifyTake(pdTRUE, pdMS_TO_TICKS(slice));
        esp_task_wdt_reset();
    }
    return false;
}

void mirror_hid(uint8_t buttons, uint8_t mods, const uint8_t keys[6]) {
    Lock l;
    S.buttons = buttons;
    S.mods = mods;
    memcpy(S.keys, keys, 6);
    update_held(now_ms());
}

bool rel(const Run& r, uint8_t buttons, int16_t dx, int16_t dy, int8_t wheel = 0, int8_t pan = 0) {
    esp_task_wdt_reset();  // every report: long zero-gap actions (DRAG 1000 steps) stay under the TWDT
    if (usb::send_rel(buttons, dx, dy, wheel, pan, &g_cancel_gen, r.gen) != usb::Send::kOk) return false;
    Lock l;
    S.buttons = buttons;
    update_held(now_ms());
    return true;
}

bool kbd(const Run& r, uint8_t mods, const uint8_t keys[6]) {
    esp_task_wdt_reset();
    if (usb::send_kbd(mods, keys, &g_cancel_gen, r.gen) != usb::Send::kOk) return false;
    uint8_t b;
    {
        Lock l;
        b = S.buttons;
    }
    mirror_hid(b, mods, keys);
    return true;
}

bool consumer(const Run& r, uint16_t usage) {
    esp_task_wdt_reset();
    return usb::send_consumer(usage, &g_cancel_gen, r.gen) == usb::Send::kOk;
}

bool abs_move(const Run& r, uint16_t x, uint16_t y) {
    esp_task_wdt_reset();
    if (x == 0 && y == 0) x = 1;  // Windows ignores an absolute report of exactly (0,0) (measured, SPEC 5.6)
    return usb::send_abs(x, y, &g_cancel_gen, r.gen) == usb::Send::kOk;
}

// Runs one action. Returns true when it completed; `done` counts TYPE pairs.
bool run_action(const Command& c, const Run& r, uint8_t* done) {
    uint8_t buttons;
    {
        Lock l;
        buttons = S.buttons;
    }
    const uint8_t none[6] = {0};
    switch (c.code) {
        case code::kMoveAbs: return abs_move(r, c.u.move_abs.x, c.u.move_abs.y);
        case code::kMoveRel: {
            int32_t dx = c.u.move_rel.dx, dy = c.u.move_rel.dy;
            do {  // chunks of at most 127 counts every 8 ms (SPEC 5.6)
                const int16_t sx = static_cast<int16_t>(dx > 127 ? 127 : (dx < -127 ? -127 : dx));
                const int16_t sy = static_cast<int16_t>(dy > 127 ? 127 : (dy < -127 ? -127 : dy));
                if (!rel(r, buttons, sx, sy)) return false;
                dx -= sx;
                dy -= sy;
                if ((dx || dy) && !wait(r, 8)) return false;
            } while (dx || dy);
            return true;
        }
        case code::kButtons: return rel(r, c.u.buttons.mask, 0, 0);
        case code::kClick: {
            const uint8_t bit = static_cast<uint8_t>(1 << (c.u.click.button - 1));
            for (uint8_t i = 0; i < c.u.click.count; i++) {
                if (!rel(r, buttons | bit, 0, 0) || !wait(r, c.u.click.hold_ms)) return false;
                if (!rel(r, buttons, 0, 0)) return false;
                if (i + 1 < c.u.click.count && !wait(r, c.u.click.gap_ms)) return false;
            }
            return true;
        }
        case code::kWheel:
            for (uint8_t i = 0; i < c.u.wheel.count; i++) {
                if (!rel(r, buttons, 0, 0, c.u.wheel.v, c.u.wheel.h)) return false;
                if (i + 1 < c.u.wheel.count && !wait(r, c.u.wheel.interval_ms)) return false;
            }
            return true;
        case code::kDrag: {
            const auto& d = c.u.drag;
            const uint8_t bit = static_cast<uint8_t>(1 << (d.button - 1));
            if (!abs_move(r, d.x0, d.y0) || !rel(r, buttons | bit, 0, 0) || !wait(r, d.pre_ms)) return false;
            for (uint16_t i = 1; i <= d.steps; i++) {
                const int32_t x = d.x0 + (static_cast<int32_t>(d.x1) - d.x0) * i / d.steps;
                const int32_t y = d.y0 + (static_cast<int32_t>(d.y1) - d.y0) * i / d.steps;
                if (!abs_move(r, static_cast<uint16_t>(x), static_cast<uint16_t>(y))) return false;
                if (!wait(r, d.duration_ms / d.steps)) return false;
            }
            return wait(r, d.post_ms);  // the button stays held; the host releases it (SPEC 5.6)
        }
        case code::kKeys: return kbd(r, c.u.keys.mods, c.u.keys.keys);
        case code::kTap: {
            const uint8_t keys[6] = {c.u.tap.key, 0, 0, 0, 0, 0};
            return kbd(r, c.u.tap.mods, keys) && wait(r, c.u.tap.hold_ms) && kbd(r, 0, none);
        }
        case code::kType: {
            const uint16_t half = c.u.type.per_key_ms / 2;
            for (uint8_t i = 0; i < c.u.type.n; i++) {
                const uint8_t keys[6] = {c.u.type.pairs[i][1], 0, 0, 0, 0, 0};
                // down/up per pair: a repeated key always gets an "up" in between
                if (!kbd(r, c.u.type.pairs[i][0], keys) || !wait(r, half)) return false;
                if (!kbd(r, 0, none) || !wait(r, half)) return false;
                *done = static_cast<uint8_t>(i + 1);
            }
            return true;
        }
        case code::kConsumer: {
            const auto& k = c.u.consumer;
            for (uint8_t i = 0; i < k.count; i++) {
                // gap = hold; the key is always released before the action ends (SPEC 5.6)
                if (!consumer(r, k.usage) || !wait(r, k.hold_ms) || !consumer(r, 0)) return false;
                if (i + 1 < k.count && !wait(r, k.hold_ms)) return false;
            }
            return true;
        }
        default: return true;
    }
}

// Neutral sequence: buttons 0, keyboard empty, no consumer key. A failure while USB is ready disarms (FAULT).
// Returns false on that failure. While USB is not ready there is nothing to release now; the
// epoch rule makes the first report after resume a neutral one.
bool neutral() {
    const uint8_t none[6] = {0};
    bool fault = false;
    const uint32_t epoch = usb::epoch();
    if (usb::ready()) {
        const bool a = usb::send_rel(0, 0, 0, 0, 0, nullptr, 0) == usb::Send::kOk;
        const bool b = usb::send_kbd(0, none, nullptr, 0) == usb::Send::kOk;
        const bool k = usb::send_consumer(0, nullptr, 0) == usb::Send::kOk;
        fault = !(a && b && k) && usb::ready();
        if (a && b && k) usb::set_neutral_epoch(epoch);
    }
    PendingEvent ev{};
    {
        Lock l;
        S.buttons = 0;
        S.mods = 0;
        memset(S.keys, 0, sizeof S.keys);
        S.held_n = 0;
        if (fault) {
            S.armed = false;
            S.fault = true;
            ev = make_event(code::kEvtFault, kFaultNeutral);
        }
    }
    if (fault) {
        ESP_LOGE(TAG, "neutral report failed: disarmed");
        send_event(ev);
    }
    return !fault;
}

void exec_task(void*) {
    esp_task_wdt_add(nullptr);
    for (;;) {
        esp_task_wdt_reset();
        ulTaskNotifyTake(pdTRUE, pdMS_TO_TICKS(50));
        if (g_neutral_req.exchange(false)) {
            g_neutral_ok.store(neutral());
            xSemaphoreGive(g_neutral_done);
        }
        Command cmd;
        uint16_t seq, session;
        Run r{};
        {
            Lock l;
            if (!(S.slot.used && S.slot.running && S.slot.pending)) continue;
            S.slot.pending = false;
            cmd = S.slot.cmd;
            seq = S.slot.seq;
            session = S.slot.session;
            r.gen = S.slot.gen;  // captured at acceptance: a cancel in between is not missed
        }
        uint8_t done = 0;
        // first report of a new USB epoch must be neutral (mount/resume, SPEC 5.4)
        if (usb::neutral_pending() && usb::ready()) neutral();
        bool ok = alive(r) && run_action(cmd, r, &done);
        uint8_t data[2];
        uint8_t len = 0;
        Status st = Status::kOk;
        bool send = false;
        for (;;) {
            if (!ok) {
                // consume the request first: one arriving during neutral() stays set for later
                g_neutral_req.exchange(false);
                g_neutral_ok.store(neutral());  // before the ABORTED reply (SPEC 5.4)
            }
            Lock l;
            // request_cancel bumps the generation under this same lock: checking it here makes
            // "OK" and a concurrent cancel mutually exclusive (no OK before the neutral)
            if (ok && g_cancel_gen.load() != r.gen) {
                ok = false;
                continue;  // unlock, send the neutral, then report ABORTED
            }
            len = 0;
            if (ok) {
                if (cmd.code == code::kType) data[len++] = cmd.u.type.n;
            } else {
                st = Status::kAborted;
                // no explicit cancel: the report could not be sent (USB suspended or gone)
                const uint8_t fallback = usb::ready() ? uint8_t{kAbortCmd} : uint8_t{kUsb};
                data[len++] = S.cancel_reason ? S.cancel_reason : fallback;
                if (cmd.code == code::kType) data[len++] = done;
            }
            // the result belongs to the slot only if the slot still holds this action (SPEC 5.4, r4)
            if (S.slot.used && S.slot.running && S.slot.seq == seq && S.slot.session == session) {
                S.slot.running = false;
                S.slot.status = st;
                memcpy(S.slot.data, data, len);
                S.slot.data_len = len;
                send = S.session_active && S.session == session;
            }
            break;
        }
        if (send) send_reply(cmd.code, st, false, data, len, session, seq);
        if (!ok) xSemaphoreGive(g_neutral_done);
    }
}

// ---- rx task

void reply_now(const Frame& f, Status st, const uint8_t* data = nullptr, size_t len = 0) {
    send_reply(f.kind, st, false, data, len, f.session, f.seq);
}

void handle_hello(const Frame& f, const Command& c) {
    ota::abort();  // a new session drops a transfer or a waiting update (not a confirmed one)
    if (!cancel_and_wait(kNewSession)) {
        // inputs may still be held on the host: no new session until a neutral goes out
        ESP_LOGW(TAG, "HELLO: neutral not confirmed");
        return reply_now(f, Status::kFault);
    }
    HelloInfo h{};
    uint16_t session;
    {
        Lock l;
        S.session = static_cast<uint16_t>(S.session + 1);
        if (S.session == 0) S.session = 1;
        session = S.session;
        S.session_active = true;
        S.slot = Slot{};
        S.wd_ms = c.u.hello.wd_ms;
        S.last_rx = now_ms();
        h.proto = kVersion;
        memcpy(h.fw, kFwVersion, 3);
        h.caps = kCapsV1 | kCapsConsumer | kCapsOta;
        memcpy(h.mac, S.mac, 6);
        h.max_payload = kMaxPayload;
        h.armed = S.armed;
        h.boot_id = S.boot_id;
        h.session = session;
        h.reset_reason = S.reset_reason;
    }
    uint8_t data[kHelloInfoLen];
    encode_hello_info(h, data);
    send_reply(code::kHello, Status::kOk, false, data, sizeof data, session, f.seq);
}

// The reports the host's check sends to a new image before OTA_COMMIT: nothing on the desktop.
bool no_effect(const Command& c) {
    switch (c.code) {
        case code::kMoveRel: return c.u.move_rel.dx == 0 && c.u.move_rel.dy == 0;
        case code::kButtons: return c.u.buttons.mask == 0;
        case code::kKeys: {
            uint8_t any = c.u.keys.mods;
            for (uint8_t k : c.u.keys.keys) any |= k;
            return any == 0;
        }
        default: return false;
    }
}

void handle_action(const Frame& f, const Command& c) {
    const uint16_t crc_p = crc16(f.payload, f.len);
    Status st = Status::kOk;
    bool dup = false;
    uint8_t data[2];
    uint8_t len = 0;
    {
        Lock l;
        Slot& s = S.slot;
        if (!S.session_active || f.session != S.session) {
            st = Status::kStaleSession;  // DTR drop or a new HELLO since handle_frame checked
        } else if (s.used && s.seq == f.seq) {  // retransmission rules first (SPEC 6.2)
            if (s.crc_p != crc_p) {
                st = Status::kSeqReuse;
            } else if (s.running) {
                st = Status::kInProgress;
            } else {
                st = s.status;
                dup = true;
                len = s.data_len;
                memcpy(data, s.data, len);
            }
        } else if (s.used && s.running) {
            st = Status::kBusy;
        } else if (ota::state() != ota::State::kIdle) {
            st = Status::kBusy;  // a firmware update is in progress (SPEC 16 M12)
        } else if (ota::unverified() && !no_effect(c)) {
            st = Status::kOtaFailed;  // a new image takes only the host's check until OTA_COMMIT
            data[0] = 8;
            len = 1;
        } else if (!S.armed) {
            st = Status::kDisarmed;
        } else if (!usb::ready()) {
            st = Status::kUsbNotReady;
        } else {
            bool conflict = false;  // SPEC 5.6: never re-press or release a held input implicitly
            if (c.code == code::kClick) conflict = S.buttons & (1 << (c.u.click.button - 1));
            if (c.code == code::kDrag) conflict = S.buttons & (1 << (c.u.drag.button - 1));
            if (c.code == code::kTap || c.code == code::kType) conflict = kbd_held();
#ifdef CONFIG_OPEN_HANDS_TEST_REJECT_KEYS
            if (c.code == code::kKeys) conflict = true;  // test image: fails the post-update check
#endif
            if (conflict) {
                st = Status::kBadArgs;
            } else {
                s = Slot{};
                s.used = s.running = s.pending = true;
                s.seq = f.seq;
                s.crc_p = crc_p;
                s.session = S.session;
                s.gen = g_cancel_gen.load();
                s.cmd = c;
                S.cancel_reason = 0;
                xTaskNotifyGive(g_exec);
                return;  // the reply comes from exec when the action ends
            }
        }
    }
    send_reply(f.kind, st, dup, data, len, f.session, f.seq);
}

// OTA_BEGIN..OTA_ABORT (SPEC 16 M12): immediate, outside the action slot.
void handle_ota(const Frame& f, const Command& c, uint32_t now) {
    ota::Result r{};
    switch (c.code) {
        case code::kOtaBegin: {
            Status pre = Status::kOk;
            {
                Lock l;
                if (!S.armed) pre = Status::kDisarmed;
                else if ((S.slot.used && S.slot.running) || held_any()) pre = Status::kBusy;
            }
            r = pre == Status::kOk ? ota::begin(c.u.ota_begin.size, c.u.ota_begin.sha256, now) : ota::Result{pre, false, {}, 0};
            // BOOT pressed between the check and begin(): safety_task saw no transfer to drop
            bool disarmed = false;
            if (r.status == Status::kOk) {
                Lock l;
                disarmed = !S.armed;
            }
            if (disarmed) {
                ota::abort();
                r = ota::Result{Status::kDisarmed, false, {}, 0};
            }
            break;
        }
        case code::kOtaData: r = ota::data(c.u.ota_data.offset, c.u.ota_data.data, c.u.ota_data.n, now); break;
        case code::kOtaEnd: {
            const bool held = gpio_get_level(static_cast<gpio_num_t>(CONFIG_OPEN_HANDS_BOOT_GPIO)) == 0;  // raw, no debounce
            r = ota::end(f.session, f.seq, held, now);
            break;
        }
        case code::kOtaCommit: r = ota::commit(f.session, f.seq, c.u.ota_commit.digest); break;
        default: {
            if (ota::abort()) {
                PendingEvent e;
                {
                    Lock l;
                    e = make_event(code::kEvtOta, 0);
                }
                send_event(e);
            }
            r = ota::Result{Status::kOk, false, {}, 0};
            break;
        }
    }
    send_reply(f.kind, r.status, r.duplicate, r.data, r.len, f.session, f.seq);
}

void handle_frame(const Frame& f) {
    Command c;
    const Status parsed = parse_command(f.kind, f.payload, f.len, &c);
    const uint32_t now = now_ms();
    bool current;
    {
        Lock l;
        current = S.session_active && f.session == S.session;
    }
    if (parsed != Status::kOk) {
        if (f.kind != code::kHello && !current) {
            reply_now(f, Status::kStaleSession);
        } else {
            if (current) {
                Lock l;
                S.last_rx = now;  // valid frame of this session, only its args are bad
            }
            reply_now(f, parsed);
        }
        return;
    }
    if (c.code == code::kHello) return handle_hello(f, c);
    if (!current) return reply_now(f, Status::kStaleSession);  // does not feed the watchdog
    {
        Lock l;
        S.last_rx = now;
    }
    switch (c.code) {
        case code::kPing: {
            const uint8_t d[4] = {static_cast<uint8_t>(now), static_cast<uint8_t>(now >> 8),
                                  static_cast<uint8_t>(now >> 16), static_cast<uint8_t>(now >> 24)};
            return reply_now(f, Status::kOk, d, 4);
        }
        case code::kStatus: {
            StatusInfo si{};
            {
                Lock l;
                si.armed = S.armed;
                si.buttons = S.buttons;
                si.mods = S.mods;
                memcpy(si.keys, S.keys, 6);
                si.slot_seq = S.slot.used ? S.slot.seq : 0;
                si.slot_state = !S.slot.used ? 0 : (S.slot.running ? 1 : 2);
                si.slot_status = (S.slot.used && !S.slot.running) ? static_cast<uint8_t>(S.slot.status) : 0;
                si.last_evt = S.last_evt;
                si.boot_id = S.boot_id;
                si.reset_reason = S.reset_reason;
            }
            si.kbd_leds = usb::kbd_leds();
            si.usb = static_cast<uint8_t>((usb::mounted() ? 1 : 0) | (usb::suspended() ? 2 : 0));
            si.uptime_ms = now;
            uint8_t d[kStatusInfoLen];
            encode_status_info(si, d);
            return reply_now(f, Status::kOk, d, sizeof d);
        }
        case code::kAbort:
        case code::kReleaseAll:
            return reply_now(f, cancel_and_wait(kAbortCmd) ? Status::kOk : Status::kFault);
        case code::kOtaBegin:
        case code::kOtaData:
        case code::kOtaEnd:
        case code::kOtaCommit:
        case code::kOtaAbort: return handle_ota(f, c, now);
        default: return handle_action(f, c);
    }
}

void rx_task(void*) {
    esp_task_wdt_add(nullptr);
    Decoder dec;
    uint8_t buf[64];
    for (;;) {
        esp_task_wdt_reset();
        const size_t n = xStreamBufferReceive(g_rx, buf, sizeof buf, pdMS_TO_TICKS(100));
        for (size_t i = 0; i < n; i++) {
            Frame f{};
            FrameError e;
            if (dec.push(buf[i], &f, &e) == Decoder::Result::kFrame) {
                handle_frame(f);
                esp_task_wdt_reset();  // each reply may wait up to ~200 ms for CDC TX space
            }
            // decode errors are dropped silently: seq/session are untrusted (SPEC 6.1)
        }
    }
}

// ---- safety task

// Status LED colour (SPEC 5.5): green = armed with a host session, yellow = armed without one,
// red = disarmed, red blinking = fault, blue while an action runs (at least 80 ms), purple for
// 300 ms after the watchdog or max hold fired. Dim: the LED sits next to the user.
led::Rgb led_colour(uint32_t now, uint32_t purple_until, uint32_t blue_until) {
    constexpr uint8_t L = 24;
    const ota::State o = ota::state();
    if (o == ota::State::kAwait) return ota::blink_on(now) ? led::Rgb{L, L, L} : led::Rgb{0, 0, 0};
    if (o == ota::State::kCommitted) return {L, L, L};
    if (static_cast<int32_t>(purple_until - now) > 0) return {L, 0, L};
    if (!S.armed) return (S.fault && (now / 250) % 2) ? led::Rgb{0, 0, 0} : led::Rgb{L, 0, 0};
    if (static_cast<int32_t>(blue_until - now) > 0) return {0, 0, L};
    return S.session_active ? led::Rgb{0, L, 0} : led::Rgb{L, L / 2, 0};
}

void safety_task(void*) {
    esp_task_wdt_add(nullptr);
    const gpio_num_t boot = static_cast<gpio_num_t>(CONFIG_OPEN_HANDS_BOOT_GPIO);
    int raw_prev = 1, stable = 1, same = 0;
    uint32_t press_start = 0;
    bool pressed = false, armed_by_hold = false;
    bool was_ready = usb::ready(), was_dtr = usb::dtr();
    uint8_t last_leds = usb::kbd_leds();
    uint32_t purple_until = 0, blue_until = 0;
    for (;;) {
        esp_task_wdt_reset();
        vTaskDelay(pdMS_TO_TICKS(10));
        const uint32_t now = now_ms();
        PendingEvent evs[4];
        int n_ev = 0;
        led::Rgb colour{};

        // BOOT: debounce 30 ms; press = stop + disarm at once, 2 s hold = arm (SPEC 5.5)
        const int raw = gpio_get_level(boot);
        same = (raw == raw_prev) ? same + 1 : 0;
        raw_prev = raw;
        bool press_edge = false, release_edge = false;
        if (same >= 3 && raw != stable) {
            stable = raw;
            pressed = (stable == 0);
            press_edge = pressed;
            release_edge = !pressed;
            if (pressed) {
                press_start = now;
                armed_by_hold = false;
                Lock l;
                request_cancel(kBoot);
                S.armed = false;
                evs[n_ev++] = make_event(code::kEvtKill, 0);
            }
        }
        if (pressed && !armed_by_hold && now - press_start >= 2000) {
            armed_by_hold = true;
            Lock l;
            S.armed = true;
            S.fault = false;
            evs[n_ev++] = make_event(code::kEvtKill, 1);
        }

        // firmware update: the gesture, the timeouts, then the restart (SPEC 16 M12)
        const int ota_r = ota::tick(now, pressed, press_edge, release_edge);
        if (ota_r >= 0) {
            Lock l;
            if (ota_r == 1) {
                g_neutral_req.store(true);  // release everything before the restart
                xTaskNotifyGive(g_exec);
            }
            if (n_ev < 4) evs[n_ev++] = make_event(code::kEvtOta, static_cast<uint8_t>(ota_r));
        }
        if (ota::restart_due(now)) {
            ESP_LOGI(TAG, "restarting into the new firmware");
            esp_restart();
        }

        // USB suspend/unmount: abort, the result stays in the slot; on resume: neutral first
        const bool ready = usb::ready();
        if (ready != was_ready) {
            if (!ready) ota::abort();
            Lock l;
            if (!ready) {
                request_cancel(kUsb);
            } else {
                g_neutral_req.store(true);
                xTaskNotifyGive(g_exec);
            }
            if (n_ev < 4) evs[n_ev++] = make_event(code::kEvtUsb, usb::mounted() ? 1 : 0, usb::suspended() ? 1 : 0);
            was_ready = ready;
        }

        // keyboard LEDs (Caps Lock state for esp_type) changed by the OS (SPEC 6.4)
        const uint8_t leds = usb::kbd_leds();
        if (leds != last_leds) {
            last_leds = leds;
            Lock l;
            if (S.session_active && n_ev < 4) evs[n_ev++] = make_event(code::kEvtKbdLeds, leds);
        }

        // DTR drop = the host closed the port: like a watchdog now, and the session ends
        const bool dtr = usb::dtr();
        if (was_dtr && !dtr) {
            ota::abort();  // the host is gone: a transfer or a waiting update ends with it
            Lock l;
            request_cancel(kNewSession);
            S.session_active = false;
        }
        was_dtr = dtr;

        {
            Lock l;
            const bool running = S.slot.used && S.slot.running;
            if (S.session_active && (held_any() || running) && now - S.last_rx >= S.wd_ms) {
                if (n_ev < 4) evs[n_ev++] = make_event(code::kEvtWatchdog, S.buttons, S.mods);
                request_cancel(kWatchdog);
                S.last_rx = now;  // fire again only after another full period if neutral failed
                purple_until = now + 300;
            } else if (S.held_n && longest_hold(now) >= CONFIG_OPEN_HANDS_MAX_HOLD_MS) {
                if (n_ev < 4) evs[n_ev++] = make_event(code::kEvtMaxHold, S.buttons, S.mods);
                request_cancel(kMaxHold);
                for (uint8_t i = 0; i < S.held_n; i++) S.held[i].since = now;
                purple_until = now + 300;
            }
            if (running) blue_until = now + 80;
            colour = led_colour(now, purple_until, blue_until);
        }
        led::show(colour);  // outside the lock: a refresh takes tens of microseconds
        for (int i = 0; i < n_ev; i++) send_event(evs[i]);
    }
}

bool armed_after_reset(esp_reset_reason_t r) {
    switch (r) {
        case ESP_RST_POWERON:
        case ESP_RST_EXT:
        case ESP_RST_SW:
        case ESP_RST_USB: return CONFIG_OPEN_HANDS_ARMED_ON_POWERON;
        default: return false;  // panic, watchdogs, brownout, ...: start disarmed (SPEC 5.5)
    }
}

}  // namespace

void on_cdc_rx(const uint8_t* data, size_t len) {
    if (g_rx) xStreamBufferSend(g_rx, data, len, 0);
}

void start() {
    g_mu = xSemaphoreCreateMutex();
    g_neutral_done = xSemaphoreCreateBinary();
    g_rx = xStreamBufferCreate(2048, 1);

    const esp_reset_reason_t rr = esp_reset_reason();
    S = State{};
    S.reset_reason = static_cast<uint8_t>(rr);
    S.armed = armed_after_reset(rr);
    S.boot_id = esp_random();
    S.session = static_cast<uint16_t>(esp_random());
    S.wd_ms = 1500;
    esp_efuse_mac_get_default(S.mac);

    gpio_config_t io = {};
    io.pin_bit_mask = 1ULL << CONFIG_OPEN_HANDS_BOOT_GPIO;
    io.mode = GPIO_MODE_INPUT;
    io.pull_up_en = GPIO_PULLUP_ENABLE;
    gpio_config(&io);
    led::init();
    ota::init();

    xTaskCreate(exec_task, "exec", 4096, nullptr, 6, &g_exec);
    xTaskCreate(rx_task, "rx", 6144, nullptr, 5, nullptr);  // OTA flash calls need the room
    xTaskCreate(safety_task, "safety", 4096, nullptr, 7, nullptr);
    ESP_LOGI(TAG, "open_hands fw %u.%u.%u, reset reason %d, %s", kFwVersion[0], kFwVersion[1], kFwVersion[2],
             static_cast<int>(rr), S.armed ? "armed" : "DISARMED");
}

}  // namespace engine
}  // namespace open_hands
