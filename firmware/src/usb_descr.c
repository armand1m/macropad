// ===================================================================================
// USB Descriptors
// ===================================================================================

#include "usb_descr.h"

// ===================================================================================
// Device Descriptor
// ===================================================================================
__code const USB_DEV_DESCR DevDescr = {
  .bLength            = sizeof(DevDescr),       // size of the descriptor in bytes: 18
  .bDescriptorType    = USB_DESCR_TYP_DEVICE,   // device descriptor: 0x01
  .bcdUSB             = 0x0110,                 // USB specification: USB 1.1
  .bDeviceClass       = 0,                      // interface will define class
  .bDeviceSubClass    = 0,                      // unused
  .bDeviceProtocol    = 0,                      // unused
  .bMaxPacketSize0    = EP0_SIZE,               // maximum packet size for Endpoint 0
  .idVendor           = USB_VENDOR_ID,          // VID
  .idProduct          = USB_PRODUCT_ID,         // PID
  .bcdDevice          = USB_DEVICE_VERSION,     // device version
  .iManufacturer      = 1,                      // index of Manufacturer String Descr
  .iProduct           = 2,                      // index of Product String Descriptor
  .iSerialNumber      = 3,                      // index of Serial Number String Descr
  .bNumConfigurations = 1                       // number of possible configurations
};

// ===================================================================================
// HID Report Descriptor
// ===================================================================================
__code const uint8_t ReportDescr[] ={
  // Standard keyboard
  0x05, 0x01,           // USAGE_PAGE (Generic Desktop)
  0x09, 0x06,           // USAGE (Keyboard)
  0xa1, 0x01,           // COLLECTION (Application)
  0x85, 0x01,           //   REPORT_ID (1)
  0x05, 0x07,           //   USAGE_PAGE (Keyboard)
  0x19, 0xe0,           //   USAGE_MINIMUM (Keyboard LeftControl)
  0x29, 0xe7,           //   USAGE_MAXIMUM (Keyboard Right GUI)
  0x15, 0x00,           //   LOGICAL_MINIMUM (0)
  0x25, 0x01,           //   LOGICAL_MAXIMUM (1)
  0x75, 0x01,           //   REPORT_SIZE (1)
  0x95, 0x08,           //   REPORT_COUNT (8)
  0x81, 0x02,           //   INPUT (Data,Var,Abs)
  0x75, 0x08,           //   REPORT_SIZE (8)
  0x95, 0x01,           //   REPORT_COUNT (1)
  0x81, 0x03,           //   INPUT (Cnst,Var,Abs)
  0x19, 0x00,           //   USAGE_MINIMUM (Reserved (no event indicated))
  0x29, 0xe7,           //   USAGE_MAXIMUM (Keyboard Right GUI)
  0x15, 0x00,           //   LOGICAL_MINIMUM (0)
  0x26, 0xff, 0x00,     //   LOGICAL_MAXIMUM (255)
  0x75, 0x08,           //   REPORT_SIZE (8)
  0x95, 0x05,           //   REPORT_COUNT (5)
  0x81, 0x00,           //   INPUT (Data,Ary,Abs)
  0x05, 0x08,           //   USAGE_PAGE (LEDs)
  0x19, 0x01,           //   USAGE_MINIMUM (Num Lock)
  0x29, 0x05,           //   USAGE_MAXIMUM (Kana)
  0x15, 0x00,           //   LOGICAL_MINIMUM (0)
  0x25, 0x01,           //   LOGICAL_MAXIMUM (1)
  0x75, 0x01,           //   REPORT_SIZE (1)
  0x95, 0x05,           //   REPORT_COUNT (5)
  0x91, 0x02,           //   OUTPUT (Data,Var,Abs)
  0x75, 0x03,           //   REPORT_SIZE (3)
  0x95, 0x01,           //   REPORT_COUNT (1)
  0x91, 0x03,           //   OUTPUT (Cnst,Var,Abs)
  0xc0,                 // END_COLLECTION

  // Consumer multimedia keyboard
  0x05, 0x0c,           // USAGE_PAGE (Consumer Devices)
  0x09, 0x01,           // USAGE (Consumer Control)
  0xa1, 0x01,           // COLLECTION (Application)
  0x85, 0x02,           //   REPORT_ID (2)
  0x19, 0x00,           //   USAGE_MINIMUM (Unassigned)
  0x2a, 0x3c, 0x02,     //   USAGE_MAXIMUM (AC Format)
  0x15, 0x00,           //   LOGICAL_MINIMUM (0)
  0x26, 0x3c, 0x02,     //   LOGICAL_MAXIMUM (572)
  0x75, 0x10,           //   REPORT_SIZE (16)
  0x95, 0x01,           //   REPORT_COUNT (1)
  0x81, 0x00,           //   INPUT (Data,Var,Abs)
  0xc0,                 // END_COLLECTION

  // Mouse: 3 buttons, x, y, wheel
  0x05, 0x01,           // USAGE_PAGE (Generic Desktop)
  0x09, 0x02,           // USAGE (Mouse)
  0xa1, 0x01,           // COLLECTION (Application)
  0x09, 0x01,           //   USAGE (Pointer)
  0xa1, 0x00,           //   COLLECTION (Physical)
  0x85, 0x03,           //     REPORT_ID (3)
  0x05, 0x09,           //     USAGE_PAGE (Button)
  0x19, 0x01,           //     USAGE_MINIMUM (Button 1)
  0x29, 0x03,           //     USAGE_MAXIMUM (Button 3)
  0x15, 0x00,           //     LOGICAL_MINIMUM (0)
  0x25, 0x01,           //     LOGICAL_MAXIMUM (1)
  0x75, 0x01,           //     REPORT_SIZE (1)
  0x95, 0x03,           //     REPORT_COUNT (3)
  0x81, 0x02,           //     INPUT (Data,Var,Abs)
  0x75, 0x05,           //     REPORT_SIZE (5)
  0x95, 0x01,           //     REPORT_COUNT (1)
  0x81, 0x03,           //     INPUT (Cnst,Var,Abs)
  0x05, 0x01,           //     USAGE_PAGE (Generic Desktop)
  0x09, 0x30,           //     USAGE (X)
  0x09, 0x31,           //     USAGE (Y)
  0x09, 0x38,           //     USAGE (Wheel)
  0x15, 0x81,           //     LOGICAL_MINIMUM (-127)
  0x25, 0x7f,           //     LOGICAL_MAXIMUM (127)
  0x75, 0x08,           //     REPORT_SIZE (8)
  0x95, 0x03,           //     REPORT_COUNT (3)
  0x81, 0x06,           //     INPUT (Data,Var,Rel)
  0xc0,                 //   END_COLLECTION
  0xc0                  // END_COLLECTION
};

// Config interface: one 64-byte feature report (no report ID) on a vendor usage page
__code const uint8_t VendorReportDescr[] = {
  0x06, 0x50, 0xff,     // USAGE_PAGE (Vendor 0xFF50)  = PROTO_USAGE_PAGE
  0x09, 0x34,           // USAGE (0x34)                = PROTO_USAGE
  0xa1, 0x01,           // COLLECTION (Application)
  0x15, 0x00,           //   LOGICAL_MINIMUM (0)
  0x26, 0xff, 0x00,     //   LOGICAL_MAXIMUM (255)
  0x75, 0x08,           //   REPORT_SIZE (8)
  0x95, 0x40,           //   REPORT_COUNT (64)         = PROTO_REPORT_SIZE
  0x09, 0x01,           //   USAGE (1)
  0xb1, 0x02,           //   FEATURE (Data,Var,Abs)
  0x95, 0x01,           //   REPORT_COUNT (1)
  0x09, 0x02,           //   USAGE (2)
  0x81, 0x02,           //   INPUT (Data,Var,Abs)      (required, never sent)
  0xc0                  // END_COLLECTION
};
__code const uint8_t VendorReportDescrLen = sizeof(VendorReportDescr);

__code const uint8_t ReportDescrLen = sizeof(ReportDescr);

// ===================================================================================
// Configuration Descriptor
// ===================================================================================
__code const USB_CFG_DESCR_HID CfgDescr = {

  // Configuration Descriptor
  .config = {
    .bLength            = sizeof(USB_CFG_DESCR),  // size of the descriptor in bytes
    .bDescriptorType    = USB_DESCR_TYP_CONFIG,   // configuration descriptor: 0x02
    .wTotalLength       = sizeof(CfgDescr),       // total length in bytes
    .bNumInterfaces     = 4,                      // keyboard/media/mouse, config, MIDI (2)
    .bConfigurationValue= 1,                      // value to select this configuration
    .iConfiguration     = 0,                      // no configuration string descriptor
    .bmAttributes       = 0x80,                   // attributes = bus powered, no wakeup
    .MaxPower           = USB_MAX_POWER_mA / 2    // in 2mA units
  },

  // Interface Descriptor
  .interface0 = {
    .bLength            = sizeof(USB_ITF_DESCR),  // size of the descriptor in bytes: 9
    .bDescriptorType    = USB_DESCR_TYP_INTERF,   // interface descriptor: 0x04
    .bInterfaceNumber   = 0,                      // number of this interface: 0
    .bAlternateSetting  = 0,                      // value used to select alternative setting
    .bNumEndpoints      = 1,                      // EP1 IN; LED output reports come on EP0
    .bInterfaceClass    = USB_DEV_CLASS_HID,      // interface class: HID (0x03)
    .bInterfaceSubClass = 1,                      // boot interface
    .bInterfaceProtocol = 1,                      // keyboard
    .iInterface         = 4                       // interface string descriptor
  },

  // HID Descriptor
  .hid0 = {
    .bLength            = sizeof(USB_HID_DESCR),  // size of the descriptor in bytes: 9
    .bDescriptorType    = USB_DESCR_TYP_HID,      // HID descriptor: 0x21
    .bcdHID             = 0x0110,                 // HID class spec version (BCD: 1.1)
    .bCountryCode       = 33,                     // country code: US
    .bNumDescriptors    = 1,                      // number of report descriptors: 1
    .bDescriptorTypeX   = USB_DESCR_TYP_REPORT,   // descriptor type: report (0x22)
    .wDescriptorLength  = sizeof(ReportDescr)     // report descriptor length
  },

  // Endpoint Descriptor: Endpoint 1 (IN, Interrupt)
  .ep1IN = {
    .bLength            = sizeof(USB_ENDP_DESCR), // size of the descriptor in bytes: 7
    .bDescriptorType    = USB_DESCR_TYP_ENDP,     // endpoint descriptor: 0x05
    .bEndpointAddress   = USB_ENDP_ADDR_EP1_IN,   // endpoint: 1, direction: IN (0x81)
    .bmAttributes       = USB_ENDP_TYPE_INTER,    // transfer type: interrupt (0x03)
    .wMaxPacketSize     = EP1_SIZE,               // max packet size
    .bInterval          = 1                       // polling intervall in ms
  },

  // Interface 1: vendor-defined HID used only for the config protocol (feature reports
  // on EP0). macOS does not treat it as a keyboard, so talking to it needs no
  // Input Monitoring permission.
  .interface1 = {
    .bLength            = sizeof(USB_ITF_DESCR),
    .bDescriptorType    = USB_DESCR_TYP_INTERF,
    .bInterfaceNumber   = 1,
    .bAlternateSetting  = 0,
    .bNumEndpoints      = 1,
    .bInterfaceClass    = USB_DEV_CLASS_HID,
    .bInterfaceSubClass = 0,                      // no boot interface
    .bInterfaceProtocol = 0,
    .iInterface         = 5
  },

  .hid1 = {
    .bLength            = sizeof(USB_HID_DESCR),
    .bDescriptorType    = USB_DESCR_TYP_HID,
    .bcdHID             = 0x0110,
    .bCountryCode       = 0,
    .bNumDescriptors    = 1,
    .bDescriptorTypeX   = USB_DESCR_TYP_REPORT,
    .wDescriptorLength  = sizeof(VendorReportDescr)
  },

  .ep3IN = {
    .bLength            = sizeof(USB_ENDP_DESCR),
    .bDescriptorType    = USB_DESCR_TYP_ENDP,
    .bEndpointAddress   = USB_ENDP_ADDR_EP3_IN,
    .bmAttributes       = USB_ENDP_TYPE_INTER,
    .wMaxPacketSize     = EP3_SIZE,
    .bInterval          = 100
  },

  // Interfaces 2 and 3: a USB-MIDI 1.0 function that only sends (device -> host). The
  // keys are an external MIDI IN jack wired to an embedded MIDI OUT jack, which the
  // host reads from bulk IN endpoint 2 as 4-byte USB-MIDI event packets.
  .midi = {
    // Audio Control interface: no endpoints, required to own the MIDI Streaming one
    9, USB_DESCR_TYP_INTERF, MIDI_ITF_AC, 0, 0, USB_DEV_CLASS_AUDIO, 0x01, 0, 0,
    // class-specific AC header: ADC 1.0, 9 bytes, 1 streaming interface
    9, USB_DESCR_TYP_CS_INTF, 0x01, 0x00, 0x01, 9, 0, 1, MIDI_ITF_MS,
    // MIDI Streaming interface: 1 endpoint
    9, USB_DESCR_TYP_INTERF, MIDI_ITF_MS, 0, 1, USB_DEV_CLASS_AUDIO, 0x03, 0, 0,
    // class-specific MS header: MSC 1.0, 36 bytes of MS descriptors (header to CS endpoint)
    7, USB_DESCR_TYP_CS_INTF, 0x01, 0x00, 0x01, 36, 0,
    // MIDI IN jack, external, ID 1: the keys
    6, USB_DESCR_TYP_CS_INTF, 0x02, 0x02, 1, 0,
    // MIDI OUT jack, embedded, ID 2: 1 input pin, fed by jack 1 pin 1
    9, USB_DESCR_TYP_CS_INTF, 0x03, 0x01, 2, 1, 1, 1, 0,
    // endpoint 2 IN, bulk, EP2_SIZE bytes (audio endpoint form: 9 bytes)
    9, USB_DESCR_TYP_ENDP, USB_ENDP_ADDR_EP2_IN, USB_ENDP_TYPE_BULK, EP2_SIZE, 0, 0, 0, 0,
    // class-specific MS bulk endpoint: 1 embedded jack, ID 2
    5, USB_DESCR_TYP_CS_ENDP, 0x01, 1, 2
  }
};

// ===================================================================================
// String Descriptors
// ===================================================================================

// Language Descriptor (Index 0)
__code const uint16_t LangDescr[] = {
  ((uint16_t)USB_DESCR_TYP_STRING << 8) | sizeof(LangDescr), 0x0409 };  // US English

// Manufacturer String Descriptor (Index 1)
__code const uint16_t ManufDescr[] = {
  ((uint16_t)USB_DESCR_TYP_STRING << 8) | sizeof(ManufDescr), MANUFACTURER_STR };

// Product String Descriptor (Index 2)
__code const uint16_t ProdDescr[] = {
  ((uint16_t)USB_DESCR_TYP_STRING << 8) | sizeof(ProdDescr), PRODUCT_STR };

// Serial String Descriptor (Index 3)
__code const uint16_t SerDescr[] = {
  ((uint16_t)USB_DESCR_TYP_STRING << 8) | sizeof(SerDescr), SERIAL_STR };

// Interface String Descriptor (Index 4)
__code const uint16_t InterfDescr[] = {
  ((uint16_t)USB_DESCR_TYP_STRING << 8) | sizeof(InterfDescr), INTERFACE_STR };

// Config Interface String Descriptor (Index 5)
__code const uint16_t ConfigItfDescr[] = {
  ((uint16_t)USB_DESCR_TYP_STRING << 8) | sizeof(ConfigItfDescr), 'P','u','s','h','-','4',' ','c','o','n','f','i','g' };
