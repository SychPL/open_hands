#include "engine.h"
#include "usb_hid.h"

extern "C" void app_main(void) {
    espmouse::usb::init(&espmouse::engine::on_cdc_rx);
    espmouse::engine::start();
}
