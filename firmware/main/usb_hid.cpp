#include "usb_hid.h"

#include <stdio.h>
#include <string.h>

#include "esp_mac.h"
#include "esp_task_wdt.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "tinyusb.h"
#include "tinyusb_cdc_acm.h"
#include "tinyusb_default_config.h"
#include "tusb.h"

namespace open_hands {
namespace usb {

namespace {

constexpr uint16_t kVid = 0x303A;
constexpr uint16_t kPid = 0x4E54;  // test PID until an official one (espressif/usb-pids)
constexpr uint16_t kBcd = 0x0102;  // bump on every descriptor change (Windows caches them)

enum : uint8_t { RID_ABS = 1, RID_REL = 2, RID_KBD = 3, RID_CONSUMER = 4 };

// Same layout as the S0 spike, variant A (measured on Windows 11, spike/RESULTS.md).
const uint8_t kReportDesc[] = {
    // ID 1: absolute pointer, X/Y only. Buttons live in ID 2 only (SPEC 5.2, D5).
    HID_USAGE_PAGE(HID_USAGE_PAGE_DESKTOP),
    HID_USAGE(HID_USAGE_DESKTOP_MOUSE),
    HID_COLLECTION(HID_COLLECTION_APPLICATION),
        HID_REPORT_ID(RID_ABS)
        HID_USAGE(HID_USAGE_DESKTOP_POINTER),
        HID_COLLECTION(HID_COLLECTION_PHYSICAL),
            HID_USAGE(HID_USAGE_DESKTOP_X),
            HID_USAGE(HID_USAGE_DESKTOP_Y),
            HID_LOGICAL_MIN(0),
            HID_LOGICAL_MAX_N(32767, 2),
            HID_REPORT_COUNT(2),
            HID_REPORT_SIZE(16),
            HID_INPUT(HID_DATA | HID_VARIABLE | HID_ABSOLUTE),
        HID_COLLECTION_END,
    HID_COLLECTION_END,
    // ID 2: relative mouse with 5 buttons, int16 X/Y, wheel, AC Pan.
    HID_USAGE_PAGE(HID_USAGE_PAGE_DESKTOP),
    HID_USAGE(HID_USAGE_DESKTOP_MOUSE),
    HID_COLLECTION(HID_COLLECTION_APPLICATION),
        HID_REPORT_ID(RID_REL)
        HID_USAGE(HID_USAGE_DESKTOP_POINTER),
        HID_COLLECTION(HID_COLLECTION_PHYSICAL),
            HID_USAGE_PAGE(HID_USAGE_PAGE_BUTTON),
            HID_USAGE_MIN(1),
            HID_USAGE_MAX(5),
            HID_LOGICAL_MIN(0),
            HID_LOGICAL_MAX(1),
            HID_REPORT_COUNT(5),
            HID_REPORT_SIZE(1),
            HID_INPUT(HID_DATA | HID_VARIABLE | HID_ABSOLUTE),
            HID_REPORT_COUNT(1),
            HID_REPORT_SIZE(3),
            HID_INPUT(HID_CONSTANT),
            HID_USAGE_PAGE(HID_USAGE_PAGE_DESKTOP),
            HID_USAGE(HID_USAGE_DESKTOP_X),
            HID_USAGE(HID_USAGE_DESKTOP_Y),
            HID_LOGICAL_MIN_N(-32767, 2),
            HID_LOGICAL_MAX_N(32767, 2),
            HID_REPORT_COUNT(2),
            HID_REPORT_SIZE(16),
            HID_INPUT(HID_DATA | HID_VARIABLE | HID_RELATIVE),
            HID_USAGE(HID_USAGE_DESKTOP_WHEEL),
            HID_LOGICAL_MIN(0x81),
            HID_LOGICAL_MAX(0x7f),
            HID_REPORT_COUNT(1),
            HID_REPORT_SIZE(8),
            HID_INPUT(HID_DATA | HID_VARIABLE | HID_RELATIVE),
            HID_USAGE_PAGE(HID_USAGE_PAGE_CONSUMER),
            HID_USAGE_N(HID_USAGE_CONSUMER_AC_PAN, 2),
            HID_LOGICAL_MIN(0x81),
            HID_LOGICAL_MAX(0x7f),
            HID_REPORT_COUNT(1),
            HID_REPORT_SIZE(8),
            HID_INPUT(HID_DATA | HID_VARIABLE | HID_RELATIVE),
        HID_COLLECTION_END,
    HID_COLLECTION_END,
    // ID 3: keyboard, 6KRO, LED output report (arrives via SET_REPORT on EP0).
    TUD_HID_REPORT_DESC_KEYBOARD(HID_REPORT_ID(RID_KBD)),
    // ID 4: Consumer Control, one 16-bit usage (0 = nothing pressed), fw 0.3.0 (SPEC 5.2).
    TUD_HID_REPORT_DESC_CONSUMER(HID_REPORT_ID(RID_CONSUMER)),
};

enum : uint8_t { ITF_CDC = 0, ITF_CDC_DATA, ITF_HID, ITF_COUNT };
constexpr uint8_t EP_CDC_NOTIF = 0x81, EP_CDC_OUT = 0x02, EP_CDC_IN = 0x82, EP_HID_IN = 0x83;
constexpr uint16_t kDescTotalLen = TUD_CONFIG_DESC_LEN + TUD_CDC_DESC_LEN + TUD_HID_DESC_LEN;

const uint8_t kConfigDesc[] = {
    TUD_CONFIG_DESCRIPTOR(1, ITF_COUNT, 0, kDescTotalLen, 0, 100),
    TUD_CDC_DESCRIPTOR(ITF_CDC, 4, EP_CDC_NOTIF, 8, EP_CDC_OUT, EP_CDC_IN, 64),
    TUD_HID_DESCRIPTOR(ITF_HID, 5, HID_ITF_PROTOCOL_NONE, sizeof(kReportDesc), EP_HID_IN, 16, 1),
};

const tusb_desc_device_t kDeviceDesc = {
    .bLength = sizeof(tusb_desc_device_t),
    .bDescriptorType = TUSB_DESC_DEVICE,
    .bcdUSB = 0x0200,
    .bDeviceClass = TUSB_CLASS_MISC,
    .bDeviceSubClass = MISC_SUBCLASS_COMMON,
    .bDeviceProtocol = MISC_PROTOCOL_IAD,
    .bMaxPacketSize0 = CFG_TUD_ENDPOINT0_SIZE,
    .idVendor = kVid,
    .idProduct = kPid,
    .bcdDevice = kBcd,
    .iManufacturer = 1,
    .iProduct = 2,
    .iSerialNumber = 3,
    .bNumConfigurations = 1,
};

const char kLangId[] = {0x09, 0x04};
char g_serial[13];
const char* g_strings[] = {kLangId, "open_hands", "open_hands", g_serial, "open_hands control", "open_hands hid"};

void (*g_on_rx)(const uint8_t*, size_t) = nullptr;
SemaphoreHandle_t g_tx_mu;
std::atomic<uint32_t> g_completed{0};
std::atomic<uint8_t> g_kbd_leds{0};
std::atomic<uint32_t> g_epoch{1};
std::atomic<uint32_t> g_neutral_epoch{0};

void usb_event(tinyusb_event_t* event, void* arg) {
    (void)arg;
    if (event->id != TINYUSB_EVENT_RESUMED) g_epoch.fetch_add(1);  // attach, detach, suspend
    if (event->id == TINYUSB_EVENT_DETACHED) g_kbd_leds.store(0);  // LED state unknown until the host sends it
}

void cdc_rx_cb(int itf, cdcacm_event_t* event) {
    (void)event;
    static uint8_t buf[CONFIG_TINYUSB_CDC_RX_BUFSIZE];
    size_t n = 0;
    if (tinyusb_cdcacm_read(static_cast<tinyusb_cdcacm_itf_t>(itf), buf, sizeof buf, &n) == ESP_OK && n &&
        g_on_rx) {
        g_on_rx(buf, n);
    }
}

bool cancelled(const std::atomic<uint32_t>* gen, uint32_t expect) { return gen && gen->load() != expect; }

Send send_report(uint8_t id, const void* data, uint16_t len, const std::atomic<uint32_t>* gen, uint32_t expect) {
    // action reports (gen != nullptr) wait for a neutral sequence in the current USB epoch
    if (gen && g_epoch.load() != g_neutral_epoch.load()) return Send::kNotReady;
    for (int i = 0; !tud_hid_ready(); i++) {
        if (cancelled(gen, expect)) return Send::kCancelled;
        if (i >= 20 || !ready()) return Send::kNotReady;
        vTaskDelay(1);  // 1 ms (CONFIG_FREERTOS_HZ=1000)
    }
    if (cancelled(gen, expect)) return Send::kCancelled;
    const uint32_t before = g_completed.load();
    if (!tud_hid_report(id, data, len)) return Send::kNotReady;
    for (int i = 0; g_completed.load() == before; i++) {  // OK = host received it (SPEC 5.4)
        if (i >= 20 || !ready()) return Send::kNotReady;
        vTaskDelay(1);
    }
    return Send::kOk;
}

}  // namespace

}  // namespace usb
}  // namespace open_hands

// ---- TinyUSB HID callbacks (C linkage)

extern "C" {

uint8_t const* tud_hid_descriptor_report_cb(uint8_t instance) {
    (void)instance;
    return open_hands::usb::kReportDesc;
}

uint16_t tud_hid_get_report_cb(uint8_t instance, uint8_t report_id, hid_report_type_t report_type, uint8_t* buffer,
                               uint16_t reqlen) {
    (void)instance;
    (void)report_id;
    (void)report_type;
    (void)buffer;
    (void)reqlen;
    return 0;
}

void tud_hid_set_report_cb(uint8_t instance, uint8_t report_id, hid_report_type_t report_type, uint8_t const* buffer,
                           uint16_t bufsize) {
    (void)instance;
    if (report_type != HID_REPORT_TYPE_OUTPUT || report_id != open_hands::usb::RID_KBD || bufsize == 0) return;
    // depending on the TinyUSB version the report ID may still be the first byte
    const uint8_t leds = bufsize >= 2 ? buffer[1] : buffer[0];
    // b0..b4 the LEDs, b7 = a LED report arrived since the host mounted us (SPEC 5.2)
    open_hands::usb::g_kbd_leds.store(static_cast<uint8_t>((leds & 0x1F) | 0x80));
}


void tud_hid_report_complete_cb(uint8_t instance, uint8_t const* report, uint16_t len) {
    (void)instance;
    (void)report;
    (void)len;
    open_hands::usb::g_completed.fetch_add(1);
}

}  // extern "C"

namespace open_hands {
namespace usb {

void init(void (*on_rx)(const uint8_t*, size_t)) {
    g_on_rx = on_rx;
    g_tx_mu = xSemaphoreCreateMutex();
    uint8_t mac[6];
    esp_efuse_mac_get_default(mac);
    snprintf(g_serial, sizeof g_serial, "%02X%02X%02X%02X%02X%02X", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);

    tinyusb_config_t cfg = TINYUSB_DEFAULT_CONFIG();
    cfg.descriptor.device = &kDeviceDesc;
    cfg.descriptor.full_speed_config = kConfigDesc;
    cfg.descriptor.string = g_strings;
    cfg.descriptor.string_count = sizeof g_strings / sizeof g_strings[0];
    cfg.event_cb = &usb_event;
#if (TUD_OPT_HIGH_SPEED)
    cfg.descriptor.high_speed_config = kConfigDesc;
#endif
    ESP_ERROR_CHECK(tinyusb_driver_install(&cfg));

    tinyusb_config_cdcacm_t acm = {};
    acm.cdc_port = TINYUSB_CDC_ACM_0;
    acm.callback_rx = &cdc_rx_cb;
    ESP_ERROR_CHECK(tinyusb_cdcacm_init(&acm));
}

bool mounted() { return tud_mounted(); }
bool suspended() { return tud_suspended(); }
bool ready() { return tud_mounted() && !tud_suspended(); }
bool dtr() { return (tud_cdc_n_get_line_state(0) & 0x01) != 0; }
uint8_t kbd_leds() { return g_kbd_leds.load(); }
uint32_t epoch() { return g_epoch.load(); }
void set_neutral_epoch(uint32_t e) { g_neutral_epoch.store(e); }
bool neutral_pending() { return g_epoch.load() != g_neutral_epoch.load(); }

bool cdc_write(const uint8_t* data, size_t len) {
    if (!ready() || !tud_cdc_n_connected(0)) return false;
    xSemaphoreTake(g_tx_mu, portMAX_DELAY);
    size_t done = 0;
    for (int tries = 0; done < len && tries < 20; tries++) {  // <= ~200 ms per frame
        done += tinyusb_cdcacm_write_queue(TINYUSB_CDC_ACM_0, data + done, len - done);
        tinyusb_cdcacm_write_flush(TINYUSB_CDC_ACM_0, pdMS_TO_TICKS(10));
        esp_task_wdt_reset();  // callers (rx, exec, safety) are all TWDT-subscribed
    }
    xSemaphoreGive(g_tx_mu);
    return done == len;
}

struct __attribute__((packed)) AbsReport {
    uint16_t x, y;
};
struct __attribute__((packed)) RelReport {
    uint8_t buttons;
    int16_t dx, dy;
    int8_t wheel, pan;
};
struct __attribute__((packed)) KbdReport {
    uint8_t mods, reserved, keys[6];
};

Send send_abs(uint16_t x, uint16_t y, const std::atomic<uint32_t>* gen, uint32_t expect) {
    AbsReport r{x, y};
    return send_report(RID_ABS, &r, sizeof r, gen, expect);
}

Send send_rel(uint8_t buttons, int16_t dx, int16_t dy, int8_t wheel, int8_t pan, const std::atomic<uint32_t>* gen,
              uint32_t expect) {
    RelReport r{buttons, dx, dy, wheel, pan};
    return send_report(RID_REL, &r, sizeof r, gen, expect);
}

Send send_kbd(uint8_t mods, const uint8_t keys[6], const std::atomic<uint32_t>* gen, uint32_t expect) {
    KbdReport r{mods, 0, {}};
    memcpy(r.keys, keys, 6);
    return send_report(RID_KBD, &r, sizeof r, gen, expect);
}

Send send_consumer(uint16_t usage, const std::atomic<uint32_t>* gen, uint32_t expect) {
    return send_report(RID_CONSUMER, &usage, sizeof usage, gen, expect);  // little-endian like HID
}

}  // namespace usb
}  // namespace open_hands
