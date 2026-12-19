// ===================================================================================
// USB Descriptors and Definitions
// ===================================================================================
//
// Definition of USB descriptors and endpoint sizes and addresses.
//
// The following must be defined in config.h:
// USB_VENDOR_ID            - Vendor ID (16-bit word)
// USB_PRODUCT_ID           - Product ID (16-bit word)
// USB_DEVICE_VERSION       - Device version (16-bit BCD)
// USB_MAX_POWER_mA         - Device max power in mA
// All string descriptors.

#pragma once
#include <stdint.h>
#include "usb.h"
#include "config.h"

// ===================================================================================
// USB Endpoint Addresses and Sizes
// ===================================================================================
#define EP0_SIZE        64          // 64 so a whole config feature report fits one packet
#define EP1_SIZE        8           // interface 0 IN: keyboard / consumer / mouse reports
#define EP2_SIZE        16          // interface 3 IN (bulk): USB-MIDI, 4 events a packet
#define EP3_SIZE        8           // interface 1 IN: required by HID, never used

#define EP0_ADDR        0
#define EP1_ADDR        (EP0_ADDR + EP0_BUF_SIZE)
#define EP2_ADDR        (EP1_ADDR + EP1_BUF_SIZE)
#define EP3_ADDR        (EP2_ADDR + EP2_BUF_SIZE)

#define EP0_BUF_SIZE    EP_BUF_SIZE(EP0_SIZE)
#define EP1_BUF_SIZE    EP_BUF_SIZE(EP1_SIZE)
#define EP2_BUF_SIZE    EP_BUF_SIZE(EP2_SIZE)
#define EP3_BUF_SIZE    EP_BUF_SIZE(EP3_SIZE)

#define EP_BUF_SIZE(x)  (x+2<64 ? x+2 : 64)

// ===================================================================================
// Device and Configuration Descriptors
// ===================================================================================
// Audio Control interface + header (18), MIDI Streaming interface + header (16), one
// external IN jack (6), one embedded OUT jack (9), bulk IN endpoint + class part (14).
#define MIDI_DESCR_LEN  63
#define MIDI_ITF_AC     2
#define MIDI_ITF_MS     3

typedef struct _USB_CFG_DESCR_HID {
  USB_CFG_DESCR config;
  USB_ITF_DESCR interface0;
  USB_HID_DESCR hid0;
  USB_ENDP_DESCR ep1IN;
  USB_ITF_DESCR interface1;         // vendor config interface (see blob_format.h PROTO_*)
  USB_HID_DESCR hid1;
  USB_ENDP_DESCR ep3IN;
  uint8_t midi[MIDI_DESCR_LEN];     // interfaces 2 and 3: USB-MIDI 1.0 (usb_descr.c)
} USB_CFG_DESCR_HID, *PUSB_CFG_DESCR_HID;
typedef USB_CFG_DESCR_HID __xdata *PXUSB_CFG_DESCR_HID;

extern __code const USB_DEV_DESCR DevDescr;
extern __code const USB_CFG_DESCR_HID CfgDescr;

// ===================================================================================
// HID Report Descriptors
// ===================================================================================
extern __code const uint8_t ReportDescr[];
extern __code const uint8_t ReportDescrLen;
extern __code const uint8_t VendorReportDescr[];
extern __code const uint8_t VendorReportDescrLen;

#define USB_REPORT_DESCR      ReportDescr
#define USB_REPORT_DESCR_LEN  ReportDescrLen

#define REPORT_ID_KEYBOARD    1
#define REPORT_ID_CONSUMER    2
#define REPORT_ID_MOUSE       3

// ===================================================================================
// String Descriptors
// ===================================================================================
extern __code const uint16_t LangDescr[];
extern __code const uint16_t ManufDescr[];
extern __code const uint16_t ProdDescr[];
extern __code const uint16_t SerDescr[];
extern __code const uint16_t InterfDescr[];
extern __code const uint16_t ConfigItfDescr[];

#define USB_STR_DESCR_i0    (uint8_t*)LangDescr
#define USB_STR_DESCR_i1    (uint8_t*)ManufDescr
#define USB_STR_DESCR_i2    (uint8_t*)ProdDescr
#define USB_STR_DESCR_i3    (uint8_t*)SerDescr
#define USB_STR_DESCR_i4    (uint8_t*)InterfDescr
#define USB_STR_DESCR_i5    (uint8_t*)ConfigItfDescr
#define USB_STR_DESCR_ix    (uint8_t*)SerDescr
