#include "engine.h"
#include "usb_hid.h"

extern "C" void app_main(void) {
    open_hands::usb::init(&open_hands::engine::on_cdc_rx);
    open_hands::engine::start();
}
