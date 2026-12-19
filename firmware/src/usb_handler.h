// ===================================================================================
// USB Handler for CH551, CH552 and CH554
// ===================================================================================

#pragma once
#include <stdint.h>
#include "usb_descr.h"

// ===================================================================================
// Endpoint Buffer
// ===================================================================================
__xdata __at (EP0_ADDR) uint8_t EP0_buffer[EP0_BUF_SIZE];     
__xdata __at (EP1_ADDR) uint8_t EP1_buffer[EP1_BUF_SIZE];
__xdata __at (EP2_ADDR) uint8_t EP2_buffer[EP2_BUF_SIZE];
__xdata __at (EP3_ADDR) uint8_t EP3_buffer[EP3_BUF_SIZE];

#define USB_setupBuf ((PUSB_SETUP_REQ)EP0_buffer)
extern uint8_t SetupReq;

// ===================================================================================
// Custom External USB Handler Functions
// ===================================================================================
void HID_setup(void);
void HID_reset(void);
void HID_EP1_IN(void);
void HID_EP2_OUT(void);
void HID_EP3_IN(void);
uint8_t HID_class_request(void);      // returns IN length, or 0xFF to stall
uint8_t HID_ep0_data_out(void);       // returns 1 if it consumed a SET_REPORT data stage

// ===================================================================================
// USB Handler Defines
// ===================================================================================
// Custom USB handler functions
#define USB_INIT_handler    HID_setup         // init custom endpoints
#define USB_RESET_handler   HID_reset         // custom USB reset handler
#define USB_CTRL_NS_handler HID_class_request // class requests (GET/SET_REPORT, SET_IDLE)
#define USB_EP0_DATA_OUT_handler HID_ep0_data_out

// Endpoint callback functions
#define EP0_SETUP_callback  USB_EP0_SETUP
#define EP0_IN_callback     USB_EP0_IN
#define EP0_OUT_callback    USB_EP0_OUT
#define EP1_IN_callback     HID_EP1_IN
#define EP2_OUT_callback    HID_EP2_OUT
#define EP3_IN_callback     HID_EP3_IN

// ===================================================================================
// Functions
// ===================================================================================
void USB_interrupt(void);
void USB_init(void);
