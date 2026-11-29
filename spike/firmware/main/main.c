// espmouse S0 spike firmware.
// USB composite: CDC-ACM (text commands, one reply line per command) + one HID
// interface with report IDs: 1 = absolute X/Y, 2 = relative mouse with buttons,
// wheel and AC Pan, 3 = keyboard (LED output report). Layout follows SPEC.md 5.2.
// No safety logic here on purpose: the spike only measures how Windows behaves.

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "esp_log.h"
#include "esp_mac.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/task.h"
#include "sdkconfig.h"
#include "tinyusb.h"
#include "tinyusb_cdc_acm.h"
#include "tinyusb_default_config.h"
#include "tusb.h"

static const char *TAG = "s0";

#define SPIKE_VID 0x303A
#define SPIKE_PID 0x4E53 // test PID for the spike only, not for distribution

#ifdef CONFIG_SPIKE_ABS_WITH_BUTTONS
#define SPIKE_VARIANT "B"
#define SPIKE_BCD 0x0002 // descriptor change => new bcdDevice (Windows caches descriptors)
#else
#define SPIKE_VARIANT "A"
#define SPIKE_BCD 0x0001
#endif

enum { RID_ABS = 1, RID_REL = 2, RID_KBD = 3 };

// ---------------------------------------------------------------- descriptors

static const uint8_t hid_report_desc[] = {
    // Report ID 1: absolute pointer. Variant A: X/Y only. Variant B: + 5 buttons always 0.
    HID_USAGE_PAGE(HID_USAGE_PAGE_DESKTOP),
    HID_USAGE(HID_USAGE_DESKTOP_MOUSE),
    HID_COLLECTION(HID_COLLECTION_APPLICATION),
        HID_REPORT_ID(RID_ABS)
        HID_USAGE(HID_USAGE_DESKTOP_POINTER),
        HID_COLLECTION(HID_COLLECTION_PHYSICAL),
#ifdef CONFIG_SPIKE_ABS_WITH_BUTTONS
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
#endif
            HID_USAGE(HID_USAGE_DESKTOP_X),
            HID_USAGE(HID_USAGE_DESKTOP_Y),
            HID_LOGICAL_MIN(0),
            HID_LOGICAL_MAX_N(32767, 2),
            HID_REPORT_COUNT(2),
            HID_REPORT_SIZE(16),
            HID_INPUT(HID_DATA | HID_VARIABLE | HID_ABSOLUTE),
        HID_COLLECTION_END,
    HID_COLLECTION_END,

    // Report ID 2: relative mouse. The only report that carries buttons.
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

    // Report ID 3: keyboard, 6KRO, LED output report.
    TUD_HID_REPORT_DESC_KEYBOARD(HID_REPORT_ID(RID_KBD)),
};

enum { ITF_CDC = 0, ITF_CDC_DATA, ITF_HID, ITF_COUNT };
#define EP_CDC_NOTIF 0x81
#define EP_CDC_OUT 0x02
#define EP_CDC_IN 0x82
#define EP_HID_IN 0x83
#define DESC_TOTAL_LEN (TUD_CONFIG_DESC_LEN + TUD_CDC_DESC_LEN + TUD_HID_DESC_LEN)

static const uint8_t config_desc[] = {
    TUD_CONFIG_DESCRIPTOR(1, ITF_COUNT, 0, DESC_TOTAL_LEN, 0, 100),
    TUD_CDC_DESCRIPTOR(ITF_CDC, 4, EP_CDC_NOTIF, 8, EP_CDC_OUT, EP_CDC_IN, 64),
    // HID IN only: the keyboard LED output report arrives via SET_REPORT on EP0.
    TUD_HID_DESCRIPTOR(ITF_HID, 5, HID_ITF_PROTOCOL_NONE, sizeof(hid_report_desc), EP_HID_IN, 16, 1),
};

static const tusb_desc_device_t dev_desc = {
    .bLength = sizeof(tusb_desc_device_t),
    .bDescriptorType = TUSB_DESC_DEVICE,
    .bcdUSB = 0x0200,
    .bDeviceClass = TUSB_CLASS_MISC, // IAD composite (CDC + HID)
    .bDeviceSubClass = MISC_SUBCLASS_COMMON,
    .bDeviceProtocol = MISC_PROTOCOL_IAD,
    .bMaxPacketSize0 = CFG_TUD_ENDPOINT0_SIZE,
    .idVendor = SPIKE_VID,
    .idProduct = SPIKE_PID,
    .bcdDevice = SPIKE_BCD,
    .iManufacturer = 1,
    .iProduct = 2,
    .iSerialNumber = 3,
    .bNumConfigurations = 1,
};

static char serial_str[13];
static const char *strings[] = {
    (const char[]){0x09, 0x04}, // 0: English (0x0409)
    "espmouse-spike",           // 1: manufacturer
    "espmouse",                 // 2: product
    serial_str,                 // 3: serial = MAC
    "espmouse control",         // 4: CDC
    "espmouse hid",             // 5: HID
};

// ---------------------------------------------------------------- reports

typedef struct __attribute__((packed)) {
#ifdef CONFIG_SPIKE_ABS_WITH_BUTTONS
    uint8_t buttons; // always 0: buttons live in report 2 only (SPEC 5.2, D5)
#endif
    uint16_t x, y;
} abs_report_t;

typedef struct __attribute__((packed)) {
    uint8_t buttons;
    int16_t dx, dy;
    int8_t wheel, pan;
} rel_report_t;

typedef struct __attribute__((packed)) {
    uint8_t mods, reserved, keys[6];
} kbd_report_t;

// Counters read by the "s" command. Written from TinyUSB and monitor tasks.
static volatile uint32_t n_sent, n_completed, n_notready;
static volatile uint32_t n_led_reports, n_mount, n_suspend, n_resume;
static volatile uint8_t kbd_leds;
static volatile bool auto_neutral = true;

static uint8_t buttons; // owned by the command task (single HID sender)

void tud_hid_report_complete_cb(uint8_t instance, uint8_t const *report, uint16_t len)
{
    (void)instance;
    (void)report;
    (void)len;
    n_completed++;
}

uint8_t const *tud_hid_descriptor_report_cb(uint8_t instance)
{
    (void)instance;
    return hid_report_desc;
}

uint16_t tud_hid_get_report_cb(uint8_t instance, uint8_t report_id, hid_report_type_t report_type,
                               uint8_t *buffer, uint16_t reqlen)
{
    (void)instance;
    (void)report_id;
    (void)report_type;
    (void)buffer;
    (void)reqlen;
    return 0;
}

void tud_hid_set_report_cb(uint8_t instance, uint8_t report_id, hid_report_type_t report_type,
                           uint8_t const *buffer, uint16_t bufsize)
{
    (void)instance;
    if (report_type != HID_REPORT_TYPE_OUTPUT || report_id != RID_KBD || bufsize == 0) {
        return;
    }
    // Depending on the TinyUSB version the report ID may still be the first byte.
    kbd_leds = (bufsize >= 2) ? buffer[1] : buffer[0];
    n_led_reports++; // never reset: the host compares values before/after re-enumeration
}

static bool hid_send(uint8_t id, const void *data, uint16_t len)
{
    for (int i = 0; i < 50 && !tud_hid_ready(); i++) {
        vTaskDelay(1); // 1 ms (CONFIG_FREERTOS_HZ=1000)
    }
    if (!tud_hid_ready() || !tud_hid_report(id, data, len)) {
        n_notready++;
        return false;
    }
    n_sent++;
    return true;
}

static bool send_abs(uint16_t x, uint16_t y)
{
    abs_report_t r = {0};
    r.x = x;
    r.y = y;
    return hid_send(RID_ABS, &r, sizeof r);
}

static bool send_rel(int16_t dx, int16_t dy, int8_t wheel, int8_t pan)
{
    rel_report_t r = {.buttons = buttons, .dx = dx, .dy = dy, .wheel = wheel, .pan = pan};
    return hid_send(RID_REL, &r, sizeof r);
}

static bool send_kbd(uint8_t mods, uint8_t key)
{
    kbd_report_t r = {.mods = mods, .keys = {key}};
    return hid_send(RID_KBD, &r, sizeof r);
}

static bool send_neutral(void)
{
    buttons = 0;
    bool ok = send_rel(0, 0, 0, 0);
    return send_kbd(0, 0) && ok;
}

// ---------------------------------------------------------------- CDC I/O

#define LINE_LEN 96
typedef struct {
    char s[LINE_LEN];
    bool internal; // queued by firmware itself: execute without a reply
} line_t;

static QueueHandle_t cmd_q;

static void reply(const char *fmt, ...)
{
    char out[224];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(out, sizeof out - 1, fmt, ap);
    va_end(ap);
    if (n < 0) {
        return;
    }
    if (n > (int)sizeof out - 2) {
        n = sizeof out - 2;
    }
    out[n++] = '\n';
    tinyusb_cdcacm_write_queue(TINYUSB_CDC_ACM_0, (const uint8_t *)out, n);
    tinyusb_cdcacm_write_flush(TINYUSB_CDC_ACM_0, pdMS_TO_TICKS(50));
}

static void cdc_rx_cb(int itf, cdcacm_event_t *event)
{
    (void)event;
    static uint8_t buf[CONFIG_TINYUSB_CDC_RX_BUFSIZE];
    static line_t line;
    static size_t len;
    static bool overflow;
    size_t n = 0;
    if (tinyusb_cdcacm_read(itf, buf, sizeof buf, &n) != ESP_OK) {
        return;
    }
    for (size_t i = 0; i < n; i++) {
        char c = (char)buf[i];
        if (c == '\r') {
            continue;
        }
        if (c == '\n') {
            if (!overflow && len > 0) {
                line.s[len] = 0;
                line.internal = false;
                xQueueSend(cmd_q, &line, 0);
            }
            len = 0;
            overflow = false;
        } else if (len < LINE_LEN - 1) {
            line.s[len++] = c;
        } else {
            overflow = true; // drop the whole line, host times out
        }
    }
}

// ---------------------------------------------------------------- commands

static long arg(char **save, long def)
{
    char *t = strtok_r(NULL, " ", save);
    return t ? strtol(t, NULL, 0) : def;
}

static long clampl(long v, long lo, long hi)
{
    return v < lo ? lo : (v > hi ? hi : v);
}

static void status(void)
{
    uint8_t ls = tud_cdc_n_get_line_state(0);
    reply("ok variant=" SPIKE_VARIANT " mounted=%d suspended=%d dtr=%d rts=%d leds=0x%02x "
          "led_reports=%lu mounts=%lu suspends=%lu resumes=%lu "
          "sent=%lu completed=%lu notready=%lu buttons=0x%02x auto_neutral=%d reset_reason=%d uptime_ms=%lld",
          tud_mounted(), tud_suspended(), ls & 1, (ls >> 1) & 1, kbd_leds,
          (unsigned long)n_led_reports, (unsigned long)n_mount,
          (unsigned long)n_suspend, (unsigned long)n_resume, (unsigned long)n_sent,
          (unsigned long)n_completed, (unsigned long)n_notready, buttons, auto_neutral,
          (int)esp_reset_reason(), esp_timer_get_time() / 1000);
}

static void execute(line_t *l)
{
    char *save = NULL;
    char *cmd = strtok_r(l->s, " ", &save);
    bool ok = true;
    if (!cmd) {
        return;
    }
    switch (cmd[0]) {
    case 'a': // a X Y          absolute move (report 1)
        ok = send_abs((uint16_t)clampl(arg(&save, 0), 0, 32767), (uint16_t)clampl(arg(&save, 0), 0, 32767));
        break;
    case 'r': // r DX DY        relative move (report 2, current buttons)
        ok = send_rel((int16_t)clampl(arg(&save, 0), -32767, 32767), (int16_t)clampl(arg(&save, 0), -32767, 32767), 0, 0);
        break;
    case 'b': // b MASK         buttons (report 2, dx=dy=0)
        buttons = (uint8_t)(arg(&save, 0) & 0x1F);
        ok = send_rel(0, 0, 0, 0);
        break;
    case 'w': // w V H          wheel / AC Pan (report 2)
        ok = send_rel(0, 0, (int8_t)clampl(arg(&save, 0), -127, 127), (int8_t)clampl(arg(&save, 0), -127, 127));
        break;
    case 'k': // k MODS KEY     keyboard state (report 3); "k 0 0" releases
        ok = send_kbd((uint8_t)arg(&save, 0), (uint8_t)arg(&save, 0));
        break;
    case 'n': // n              neutral: buttons 0, keyboard empty
        ok = send_neutral();
        break;
    case 'N': // N 0|1          auto neutral on mount/resume
        auto_neutral = arg(&save, 1) != 0;
        break;
    case 'p': { // p COUNT      report throughput test (report 2, no movement)
        long count = clampl(arg(&save, 1000), 1, 100000);
        uint32_t done0 = n_completed;
        long okn = 0;
        int64_t t0 = esp_timer_get_time();
        for (long i = 0; i < count; i++) {
            okn += send_rel(0, 0, 0, 0);
        }
        int64_t us = esp_timer_get_time() - t0;
        vTaskDelay(pdMS_TO_TICKS(20));
        if (!l->internal) {
            reply("ok count=%ld sent=%ld us=%lld completed=%lu", count, okn, us, (unsigned long)(n_completed - done0));
        }
        return;
    }
    case 'x': { // x MS         re-enumerate: disconnect for MS ms, then connect
        long ms = clampl(arg(&save, 500), 50, 10000);
        if (!l->internal) {
            reply("ok reenumerate_ms=%ld", ms);
        }
        vTaskDelay(pdMS_TO_TICKS(50)); // let the reply leave
        tud_disconnect();
        vTaskDelay(pdMS_TO_TICKS(ms));
        tud_connect();
        return;
    }
    case 's':
        if (!l->internal) {
            status();
        }
        return;
    default:
        if (!l->internal) {
            reply("err unknown command '%s' (a r b w k n N p x s)", cmd);
        }
        return;
    }
    if (!l->internal) {
        reply(ok ? "ok" : "err hid_not_ready");
    }
}

// Polls USB state: TinyUSB callbacks for mount/suspend are left to the stack.
static void monitor_task(void *arg)
{
    (void)arg;
    bool was_mounted = false, was_suspended = false;
    uint8_t last_ls = 0xFF;
    for (;;) {
        bool mounted = tud_mounted();
        bool suspended = tud_suspended();
        if (mounted && !was_mounted) {
            n_mount++;
        }
        if (suspended && !was_suspended) {
            n_suspend++;
        }
        if (!suspended && was_suspended && mounted) {
            n_resume++;
        }
        bool ready = mounted && !suspended;
        bool was_ready = was_mounted && !was_suspended;
        if (ready != was_ready || suspended != was_suspended) {
            ESP_LOGI(TAG, "usb mounted=%d suspended=%d", mounted, suspended);
            if (ready && auto_neutral) {
                line_t l = {.s = "n", .internal = true};
                xQueueSendToFront(cmd_q, &l, 0); // first report after mount/resume = neutral
            }
        }
        uint8_t ls = tud_cdc_n_get_line_state(0);
        if (ls != last_ls) {
            ESP_LOGI(TAG, "cdc dtr=%d rts=%d", ls & 1, (ls >> 1) & 1);
            last_ls = ls;
        }
        was_mounted = mounted;
        was_suspended = suspended;
        vTaskDelay(pdMS_TO_TICKS(10));
    }
}

void app_main(void)
{
    uint8_t mac[6];
    ESP_ERROR_CHECK(esp_efuse_mac_get_default(mac));
    snprintf(serial_str, sizeof serial_str, "%02X%02X%02X%02X%02X%02X", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);

    cmd_q = xQueueCreate(16, sizeof(line_t));
    assert(cmd_q);

    tinyusb_config_t cfg = TINYUSB_DEFAULT_CONFIG();
    cfg.descriptor.device = &dev_desc;
    cfg.descriptor.full_speed_config = config_desc;
    cfg.descriptor.string = strings;
    cfg.descriptor.string_count = sizeof strings / sizeof strings[0];
#if (TUD_OPT_HIGH_SPEED)
    cfg.descriptor.high_speed_config = config_desc;
#endif
    ESP_ERROR_CHECK(tinyusb_driver_install(&cfg));

    tinyusb_config_cdcacm_t acm = {
        .cdc_port = TINYUSB_CDC_ACM_0,
        .callback_rx = &cdc_rx_cb,
    };
    ESP_ERROR_CHECK(tinyusb_cdcacm_init(&acm));

    xTaskCreate(monitor_task, "usb_mon", 3072, NULL, 5, NULL);
    ESP_LOGI(TAG, "espmouse spike variant %s, serial %s, reset reason %d", SPIKE_VARIANT, serial_str, (int)esp_reset_reason());

    line_t l;
    for (;;) {
        if (xQueueReceive(cmd_q, &l, portMAX_DELAY)) {
            execute(&l);
        }
    }
}
