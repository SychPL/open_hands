// Status LED (SPEC 5.5): a WS2812 on each GPIO of CONFIG_OPEN_HANDS_LED_GPIOS. Driven only by
// safety_task; a board without an LED on a listed GPIO just has nothing listening there.
#pragma once

#include <stdint.h>

namespace open_hands {
namespace led {

struct Rgb {
    uint8_t r, g, b;
};

void init();
// Shows `c` on every configured LED; does nothing when it is already shown.
void show(Rgb c);

}  // namespace led
}  // namespace open_hands
