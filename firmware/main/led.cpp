#include "led.h"

#include <stdlib.h>

#include "esp_log.h"
#include "led_strip.h"
#include "sdkconfig.h"

namespace open_hands {
namespace led {
namespace {

const char* TAG = "led";
constexpr int kMax = 4;  // the S3 has 4 RMT TX channels; HID does not use them
led_strip_handle_t g_strips[kMax];
int g_n = 0;
Rgb g_shown{1, 1, 1};  // differs from every colour we show: the first show() always writes

}  // namespace

void init() {
    const char* p = CONFIG_OPEN_HANDS_LED_GPIOS;
    while (*p && g_n < kMax) {
        char* end;
        const long gpio = strtol(p, &end, 10);
        if (end == p) {  // a separator
            p++;
            continue;
        }
        p = end;
        if (gpio < 0) continue;
        led_strip_config_t cfg = {};
        cfg.strip_gpio_num = static_cast<int>(gpio);
        cfg.max_leds = 1;
        cfg.led_model = LED_MODEL_WS2812;
        cfg.color_component_format.format.r_pos = 1;  // WS2812 wire order: G, R, B
        cfg.color_component_format.format.g_pos = 0;
        cfg.color_component_format.format.b_pos = 2;
        cfg.color_component_format.format.w_pos = 3;
        cfg.color_component_format.format.bytes_per_color = 1;
        cfg.color_component_format.format.num_components = 3;
        led_strip_rmt_config_t rmt = {};
        rmt.resolution_hz = 10 * 1000 * 1000;
        rmt.mem_block_symbols = 48;
        if (led_strip_new_rmt_device(&cfg, &rmt, &g_strips[g_n]) == ESP_OK) {
            g_n++;
        } else {
            ESP_LOGW(TAG, "no status LED on GPIO %ld", gpio);
        }
    }
}

void show(Rgb c) {
    if (c.r == g_shown.r && c.g == g_shown.g && c.b == g_shown.b) return;
    g_shown = c;
    for (int i = 0; i < g_n; i++) {
        led_strip_set_pixel(g_strips[i], 0, c.r, c.g, c.b);
        led_strip_refresh(g_strips[i]);
    }
}

}  // namespace led
}  // namespace open_hands
