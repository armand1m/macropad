// ===================================================================================
// USB HID: interface 0 (keyboard / consumer / mouse reports on EP1, keyboard LEDs on
// EP2) and interface 1 (config protocol via feature reports on EP0, see proto.c).
// Based on wagiminator's CH55x HID functions.
// ===================================================================================

#include "ch554.h"
#include "usb.h"
#include "usb_hid.h"
#include "usb_descr.h"
#include "usb_handler.h"
#include "proto.h"

volatile __bit HID_EP1_writeBusyFlag = 0;

// 0 = no data stage pending, 1 = SET_REPORT for the config interface, 2 = other (ignored)
static volatile uint8_t setReportTarget = 0;

void HID_init(void) {
  USB_init();
  UEP1_T_LEN = 0;
  UEP3_T_LEN = 0;
}

// Wait until EP1 is free for the next report, which the caller then writes straight into
// EP1_buffer and sends with HID_send(). Gives up after ~50 ms if the host is not polling
// (e.g. asleep), so the main loop and LEDs keep running: returns 0 and the report is
// dropped.
uint8_t HID_ready(void) {
  uint16_t timeout = 0;
  while(HID_EP1_writeBusyFlag) {
    if(++timeout == 0) return 0;                            // ~65k iterations
  }
  return 1;
}

void HID_send(uint8_t len) {
  UEP1_T_LEN = len;
  HID_EP1_writeBusyFlag = 1;
  UEP1_CTRL = UEP1_CTRL & ~MASK_UEP_T_RES | UEP_T_RES_ACK;
}

// ---- USB handler hooks --------------------------------------------------------------

void HID_setup(void) {
  UEP1_DMA   = EP1_ADDR;
  UEP2_DMA   = EP2_ADDR;
  UEP3_DMA   = EP3_ADDR;
  UEP1_CTRL  = bUEP_AUTO_TOG | UEP_T_RES_NAK;
  UEP2_CTRL  = bUEP_AUTO_TOG | UEP_R_RES_ACK;
  UEP3_CTRL  = bUEP_AUTO_TOG | UEP_T_RES_NAK;
  UEP4_1_MOD = bUEP1_TX_EN;
  UEP2_3_MOD = bUEP2_RX_EN | bUEP3_TX_EN;
}

void HID_reset(void) {
  UEP1_CTRL = bUEP_AUTO_TOG | UEP_T_RES_NAK;
  UEP2_CTRL = bUEP_AUTO_TOG | UEP_R_RES_ACK;
  UEP3_CTRL = bUEP_AUTO_TOG | UEP_T_RES_NAK;
  HID_EP1_writeBusyFlag = 0;
  setReportTarget = 0;
}

void HID_EP1_IN(void) {
  UEP1_T_LEN = 0;
  UEP1_CTRL = UEP1_CTRL & ~MASK_UEP_T_RES | UEP_T_RES_NAK;
  HID_EP1_writeBusyFlag = 0;
}

void HID_EP2_OUT(void) {
  // keyboard LED report: not used
}

void HID_EP3_IN(void) {
  UEP3_T_LEN = 0;
  UEP3_CTRL = UEP3_CTRL & ~MASK_UEP_T_RES | UEP_T_RES_NAK;
}

// Class requests (called from the SETUP handler for non-standard requests).
uint8_t HID_class_request(void) {
  uint8_t itf = USB_setupBuf->wIndexL;
  if((USB_setupBuf->bRequestType & USB_REQ_TYP_MASK) != USB_REQ_TYP_CLASS) return 0xFF;

  switch(USB_setupBuf->bRequest) {
    case HID_SET_REPORT:                                    // data stage follows on EP0 OUT
      setReportTarget = (itf == 1 && USB_setupBuf->wValueH == 3) ? 1 : 2;   // 3 = feature
      return 0;
    case HID_GET_REPORT:
      if(itf == 1 && USB_setupBuf->wValueH == 3) return proto_get_report(EP0_buffer);
      return 0xFF;
    case HID_SET_IDLE:
      return 0;
    case 0x0B:                                              // SET_PROTOCOL
      return 0;
    case 0x03:                                              // GET_PROTOCOL
      EP0_buffer[0] = 1;                                    // report protocol
      return 1;
    default:
      return 0xFF;
  }
}

// EP0 OUT: data stage of a SET_REPORT.
uint8_t HID_ep0_data_out(void) {
  uint8_t target = setReportTarget;
  if(!target) return 0;
  setReportTarget = 0;
  if(target == 1 && U_TOG_OK) proto_set_report(EP0_buffer, USB_RX_LEN);
  return 1;
}
