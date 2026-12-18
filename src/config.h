// ===================================================================================
// Hardware + USB configuration: Concept & Code "Push-4" (CH552G, 4 keys, 4 NeoPixels)
// ===================================================================================
// Pin map taken from github.com/concept-code-design/push-n-turn include/device_push4.h

#pragma once

// Keys (active low, internal pull-up). Key 1 is the leftmost key (SW1).
#define PIN_KEY1            P11
#define PIN_KEY2            P17
#define PIN_KEY3            P16
#define PIN_KEY4            P15

// NeoPixels: one per key, data on P3.4, GRB order
#define PIN_NEO             P34
#define NEO_COUNT           4
#define NEO_GRB

// USB device descriptor. 1209:0001 is the pid.codes "test PID" for private/hobby use,
// so the stock firmware's 1209:CAC1 (and its config tool) is not confused with this.
#define USB_VENDOR_ID       0x1209
#define USB_PRODUCT_ID      0x0001
#define USB_DEVICE_VERSION  0x0100      // v1.0 (BCD)

#define USB_MAX_POWER_mA    150

// USB descriptor strings
#define MANUFACTURER_STR    'D','I','Y'
#define PRODUCT_STR         'P','u','s','h','-','4',' ','L','a','y','e','r','s'
#define SERIAL_STR          'P','4','L','1'
#define INTERFACE_STR       'H','I','D','-','K','e','y','b','o','a','r','d'
