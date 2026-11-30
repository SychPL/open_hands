#include "ota.h"

#include <string.h>

#include "esp_log.h"
#include "esp_ota_ops.h"
#include "esp_partition.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"

namespace open_hands {
namespace ota {
namespace {

using proto::Status;

const char* TAG = "ota";
constexpr uint32_t kTransferIdleMs = 5000;
constexpr uint32_t kAwaitMs = 60000;
constexpr uint32_t kTapMaxMs = 500;  // a press of the gesture is released before this
constexpr uint32_t kGapMaxMs = 1000;  // the second press starts this soon after the first release
constexpr uint32_t kRestartDelayMs = 200;

SemaphoreHandle_t g_mu;
State g_state = State::kIdle;
esp_ota_handle_t g_handle = 0;
const esp_partition_t* g_target = nullptr;
uint32_t g_size = 0, g_written = 0, g_progress_at = 0;
uint8_t g_digest[32], g_tail[32];
uint32_t g_last_off = UINT32_MAX;
uint8_t g_last_n = 0, g_last[proto::kOtaChunkMax];
// OTA_END and OTA_COMMIT answered once per (session, seq): a retransmission gets the same answer
uint16_t g_end_session = 0, g_end_seq = 0;
bool g_end_known = false;
uint16_t g_commit_session = 0, g_commit_seq = 0;
bool g_commit_known = false;
Result g_commit_result{};
// the gesture (SPEC 16 M12)
uint32_t g_await_at = 0, g_press_at = 0, g_first_release_at = 0, g_restart_at = 0;
bool g_released_seen = false;
uint8_t g_taps = 0;
bool g_unverified = false;

struct Lock {
    Lock() { xSemaphoreTake(g_mu, portMAX_DELAY); }
    ~Lock() { xSemaphoreGive(g_mu); }
};

Result ok() { return Result{Status::kOk, false, {}, 0}; }
Result status(Status s) { return Result{s, false, {}, 0}; }
Result failed(uint8_t err) {
    Result r{Status::kOtaFailed, false, {err}, 1};
    return r;
}

// Logs how long a flash operation took: SPEC 16 M12 requires < 500 ms (TWDT 1 s).
struct Timed {
    const char* what;
    int64_t t0 = esp_timer_get_time();
    explicit Timed(const char* w) : what(w) {}
    ~Timed() {
        const int64_t us = esp_timer_get_time() - t0;
        if (us > 20000) ESP_LOGI(TAG, "%s took %lld ms", what, us / 1000);
    }
};

void drop_transfer() {
    if (g_state == State::kTransfer && g_handle) esp_ota_abort(g_handle);
    g_handle = 0;
    g_state = State::kIdle;
}

}  // namespace

void init() {
    g_mu = xSemaphoreCreateMutex();
    const esp_partition_t* run = esp_ota_get_running_partition();
    esp_ota_img_states_t st;
    if (run && esp_ota_get_state_partition(run, &st) == ESP_OK) {
        ESP_LOGI(TAG, "running %s, image state %d%s", run->label, static_cast<int>(st),
                 st == ESP_OTA_IMG_PENDING_VERIFY ? " (waits for OTA_COMMIT, a reset rolls back)" : "");
        g_unverified = st == ESP_OTA_IMG_PENDING_VERIFY;
    }
}

bool unverified() {
    Lock l;
    return g_unverified;
}

State state() {
    Lock l;
    return g_state;
}

Result begin(uint32_t size, const uint8_t digest[32], uint32_t now) {
    Lock l;
    if (g_state == State::kCommitted) return status(Status::kBusy);
    drop_transfer();  // a new OTA_BEGIN replaces a transfer or a waiting update
    g_end_known = false;
    g_target = esp_ota_get_next_update_partition(nullptr);
    if (!g_target) return failed(kErrBegin);
    if (size < 32 || size > g_target->size) return status(Status::kBadArgs);
    esp_err_t e;
    {
        Timed t("esp_ota_begin");
        e = esp_ota_begin(g_target, OTA_WITH_SEQUENTIAL_WRITES, &g_handle);
    }
    if (e != ESP_OK) {
        ESP_LOGW(TAG, "esp_ota_begin: %s", esp_err_to_name(e));
        g_handle = 0;
        return failed(kErrBegin);
    }
    g_state = State::kTransfer;
    g_size = size;
    g_written = 0;
    g_progress_at = now;
    memcpy(g_digest, digest, 32);
    memset(g_tail, 0, sizeof g_tail);
    g_last_off = UINT32_MAX;
    Result r = ok();
    const uint32_t slot = g_target->size;
    r.data[0] = static_cast<uint8_t>(slot);
    r.data[1] = static_cast<uint8_t>(slot >> 8);
    r.data[2] = static_cast<uint8_t>(slot >> 16);
    r.data[3] = static_cast<uint8_t>(slot >> 24);
    r.len = 4;
    return r;
}

Result data(uint32_t offset, const uint8_t* bytes, uint8_t n, uint32_t now) {
    Lock l;
    if (g_state != State::kTransfer) return status(Status::kBadArgs);
    if (offset == g_last_off && n == g_last_n && memcmp(bytes, g_last, n) == 0) {
        Result r = ok();  // a retransmission of the last chunk: written already
        r.duplicate = true;
        return r;
    }
    if (offset != g_written || g_written + n > g_size) return status(Status::kBadArgs);
    esp_err_t e;
    {
        Timed t("esp_ota_write");
        e = esp_ota_write(g_handle, bytes, n);
    }
    if (e != ESP_OK) {
        ESP_LOGW(TAG, "esp_ota_write at %lu: %s", static_cast<unsigned long>(offset), esp_err_to_name(e));
        drop_transfer();
        return failed(kErrWrite);
    }
    g_written += n;
    g_progress_at = now;
    g_last_off = offset;
    g_last_n = n;
    memcpy(g_last, bytes, n);
    if (n >= 32) {
        memcpy(g_tail, bytes + n - 32, 32);
    } else {
        memmove(g_tail, g_tail + n, 32 - n);
        memcpy(g_tail + 32 - n, bytes, n);
    }
    return ok();
}

Result end(uint16_t session, uint16_t seq, bool boot_held, uint32_t now) {
    Lock l;
    if ((g_state == State::kAwait || g_state == State::kCommitted) && g_end_known && g_end_session == session &&
        g_end_seq == seq) {
        Result r = ok();
        r.duplicate = true;
        return r;
    }
    if (g_state != State::kTransfer) return status(Status::kBadArgs);
    if (boot_held) return status(Status::kBusy);  // release BOOT first: the gesture starts after OTA_END
    if (g_written != g_size || memcmp(g_tail, g_digest, 32) != 0) {
        drop_transfer();
        return failed(kErrDigest);
    }
    esp_err_t e;
    {
        Timed t("esp_ota_end");
        e = esp_ota_end(g_handle);  // checks the image, including its appended SHA-256
    }
    g_handle = 0;
    if (e != ESP_OK) {
        ESP_LOGW(TAG, "esp_ota_end: %s", esp_err_to_name(e));
        g_state = State::kIdle;
        return failed(kErrImage);
    }
    g_state = State::kAwait;
    g_await_at = now;
    g_released_seen = false;
    g_taps = 0;
    g_end_known = true;
    g_end_session = session;
    g_end_seq = seq;
    ESP_LOGI(TAG, "image of %lu bytes ready in %s: press BOOT twice to install", static_cast<unsigned long>(g_size),
             g_target->label);
    return ok();
}

Result commit(uint16_t session, uint16_t seq, const uint8_t digest[32]) {
    Lock l;
    if (g_commit_known && g_commit_session == session && g_commit_seq == seq) {
        Result r = g_commit_result;
        r.duplicate = true;
        return r;
    }
    const esp_partition_t* run = esp_ota_get_running_partition();
    esp_ota_img_states_t st;
    Result r;
    if (!run || esp_ota_get_state_partition(run, &st) != ESP_OK || st != ESP_OTA_IMG_PENDING_VERIFY) {
        r = failed(kErrNotPending);
    } else {
        uint8_t running[32];
        esp_err_t e;
        {
            Timed t("esp_partition_get_sha256");
            e = esp_partition_get_sha256(run, running);
        }
        if (e != ESP_OK || memcmp(running, digest, 32) != 0) {
            r = failed(kErrOtherImage);  // not committed: a reset rolls back (SPEC 16 M12)
        } else {
            {
                Timed t("esp_ota_mark_app_valid");
                e = esp_ota_mark_app_valid_cancel_rollback();
            }
            if (e != ESP_OK) {
                r = failed(kErrNotPending);
            } else {
                g_unverified = false;
                r = ok();
                memcpy(r.data, running, 32);
                r.len = 32;
                ESP_LOGI(TAG, "%s committed", run->label);
            }
        }
    }
    g_commit_known = true;
    g_commit_session = session;
    g_commit_seq = seq;
    g_commit_result = r;
    return r;
}

bool abort() {
    Lock l;
    const bool waiting = g_state == State::kAwait;
    if (g_state == State::kTransfer) drop_transfer();
    if (waiting) g_state = State::kIdle;
    return waiting;
}

int tick(uint32_t now, bool pressed, bool press_edge, bool release_edge) {
    Lock l;
    if (g_state == State::kTransfer) {
        if (press_edge || now - g_progress_at > kTransferIdleMs) {
            ESP_LOGW(TAG, "transfer dropped (%s)", press_edge ? "BOOT" : "no data for 5 s");
            drop_transfer();
        }
        return -1;
    }
    if (g_state != State::kAwait) return -1;
    auto cancel = [&](const char* why, int result = 0) {
        ESP_LOGI(TAG, "update cancelled: %s", why);
        g_state = State::kIdle;
        return result;
    };
    if (now - g_await_at > kAwaitMs) return cancel("no gesture in 60 s");
    if (!g_released_seen) {
        if (!pressed) g_released_seen = true;  // presses before OTA_END do not count
        return -1;
    }
    if (press_edge) {
        if (g_taps == 1 && now - g_first_release_at > kGapMaxMs) return cancel("a single press");
        g_press_at = now;
    }
    if (now - g_press_at > kTapMaxMs && (pressed || release_edge)) return cancel("BOOT held");
    if (release_edge) {
        if (++g_taps == 2) {
            esp_err_t e;
            {
                Timed t("esp_ota_set_boot_partition");
                e = esp_ota_set_boot_partition(g_target);
            }
            if (e != ESP_OK) {
                ESP_LOGW(TAG, "esp_ota_set_boot_partition: %s", esp_err_to_name(e));
                return cancel("cannot set the boot partition", 2);
            }
            g_state = State::kCommitted;  // no way back: HELLO, DTR or USB do not drop it any more
            g_restart_at = now + kRestartDelayMs;
            ESP_LOGI(TAG, "update confirmed, restarting");
            return 1;
        }
        g_first_release_at = now;
    }
    if (g_taps == 1 && !pressed && now - g_first_release_at > kGapMaxMs) return cancel("a single press");
    return -1;
}

bool restart_due(uint32_t now) {
    Lock l;
    return g_state == State::kCommitted && static_cast<int32_t>(now - g_restart_at) >= 0;
}

bool blink_on(uint32_t now) {
    Lock l;
    return g_state == State::kAwait && (now / 250) % 2 == 0;
}

}  // namespace ota
}  // namespace open_hands
