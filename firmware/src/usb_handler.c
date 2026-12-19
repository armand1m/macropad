// ===================================================================================
// USB Handler for CH551, CH552 and CH554
// ===================================================================================

#include "ch554.h"
#include "usb_handler.h"

uint8_t  SetupLen, SetupReq, UsbConfig;
__code const uint8_t *pDescr;

// ===================================================================================
// Fast Copy Function
// ===================================================================================
// Copy descriptor *pDescr to Ep0 using double pointer
// (Thanks to Ralph Doncaster)
#pragma callee_saves USB_EP0_copyDescr
void USB_EP0_copyDescr(uint8_t len) {
  len;                          // stop unreferenced argument warning
  __asm
    push ar7                    ; r7 -> stack
    mov  r7, dpl                ; r7 <- len
    inc  _XBUS_AUX              ; select dptr1
    mov  dptr, #_EP0_buffer     ; dptr1 <- EP0_buffer
    dec  _XBUS_AUX              ; select dptr0
    mov  dpl, _pDescr           ; dptr0 <- *pDescr
    mov  dph, (_pDescr + 1)
    01$:
    clr  a                      ; acc <- #0
    movc a, @a+dptr             ; acc <- *pDescr[dptr0]
    inc  dptr                   ; inc dptr0
    .DB  0xA5                   ; acc -> EP0_buffer[dptr1] & inc dptr1
    djnz r7, 01$                ; repeat len times
    pop  ar7                    ; r7 <- stack
  __endasm;
}

// ===================================================================================
// Endpoint Handler
// ===================================================================================

// Descriptors are all shorter than 256 bytes, so lengths fit 8 bits: a host asking for
// more than 255 gets the whole descriptor either way.
static __code const uint8_t * __code const StrDescr[] = {
  (__code const uint8_t *)LangDescr,  (__code const uint8_t *)ManufDescr,
  (__code const uint8_t *)ProdDescr,  (__code const uint8_t *)SerDescr,
  (__code const uint8_t *)InterfDescr, (__code const uint8_t *)ConfigItfDescr
};

void USB_EP0_SETUP(void) {
  uint8_t len = 0xFF, val, res;
  if(USB_RX_LEN == sizeof(USB_SETUP_REQ)) {
    SetupLen = USB_setupBuf->wLengthH ? 0xFF : USB_setupBuf->wLengthL;
    SetupReq = USB_setupBuf->bRequest;
    val = USB_setupBuf->wValueL;

    if(USB_setupBuf->bRequestType & USB_REQ_TYP_MASK)
      len = HID_class_request();                  // non-standard request

    else switch(SetupReq) {
      case USB_GET_DESCRIPTOR:
        switch(USB_setupBuf->wValueH) {
          case USB_DESCR_TYP_DEVICE:
            pDescr = (__code const uint8_t *)&DevDescr;
            len = sizeof(DevDescr);
            break;
          case USB_DESCR_TYP_CONFIG:
            pDescr = (__code const uint8_t *)&CfgDescr;
            len = sizeof(CfgDescr);
            break;
          case USB_DESCR_TYP_STRING:
            pDescr = val < sizeof(StrDescr) / sizeof(StrDescr[0]) ? StrDescr[val] : USB_STR_DESCR_ix;
            len = pDescr[0];
            break;
          case USB_DESCR_TYP_REPORT:
            if(val) break;
            if(USB_setupBuf->wIndexL == 0) {
              pDescr = USB_REPORT_DESCR;
              len = USB_REPORT_DESCR_LEN;
            }
            else if(USB_setupBuf->wIndexL == 1) {
              pDescr = VendorReportDescr;
              len = VendorReportDescrLen;
            }
            break;
        }
        if(len != 0xFF) {
          if(SetupLen > len) SetupLen = len;      // limit length
          len = SetupLen >= EP0_SIZE ? EP0_SIZE : SetupLen;
          USB_EP0_copyDescr(len);                 // copy descriptor to Ep0
          SetupLen -= len;
          pDescr += len;
        }
        break;

      case USB_SET_ADDRESS:
        SetupLen = val;                           // save the assigned address
        len = 0;
        break;

      case USB_GET_CONFIGURATION:
        EP0_buffer[0] = UsbConfig;
        len = SetupLen ? 1 : 0;
        break;

      case USB_SET_CONFIGURATION:
        UsbConfig = val;
        len = 0;
        break;

      case USB_GET_INTERFACE:
        EP0_buffer[0] = 0;                        // every interface has only setting 0
        len = SetupLen ? 1 : 0;
        break;

      case USB_SET_INTERFACE:
        len = 0;
        break;

      // ENDPOINT_HALT on one of our endpoints: set stalls it, clear resets its data
      // toggle and un-stalls it. Every other feature (remote wakeup is not offered)
      // is refused.
      case USB_CLEAR_FEATURE:
      case USB_SET_FEATURE:
        if((USB_setupBuf->bRequestType & USB_REQ_RECIP_MASK) != USB_REQ_RECIP_ENDP || val) break;
        res = SetupReq == USB_SET_FEATURE ? UEP_T_RES_STALL : UEP_T_RES_NAK;
        len = 0;
        switch(USB_setupBuf->wIndexL) {
          case 0x81: UEP1_CTRL = UEP1_CTRL & ~(bUEP_T_TOG | MASK_UEP_T_RES) | res; break;
          case 0x82: UEP2_CTRL = UEP2_CTRL & ~(bUEP_T_TOG | MASK_UEP_T_RES) | res; break;
          case 0x83: UEP3_CTRL = UEP3_CTRL & ~(bUEP_T_TOG | MASK_UEP_T_RES) | res; break;
          default: len = 0xFF;                    // unsupported endpoint
        }
        break;

      case USB_GET_STATUS:
        EP0_buffer[0] = 0x00;
        EP0_buffer[1] = 0x00;
        len = SetupLen >= 2 ? 2 : SetupLen;
        break;
    }
  }

  if(len == 0xFF) {
    SetupReq = 0xFF;
    UEP0_CTRL = bUEP_R_TOG | bUEP_T_TOG | UEP_R_RES_STALL | UEP_T_RES_STALL;//STALL
  }
  else {                          // Tx data to host or send 0-length packet
    UEP0_T_LEN = len;
    UEP0_CTRL = bUEP_R_TOG | bUEP_T_TOG | UEP_R_RES_ACK | UEP_T_RES_ACK;// Expect DATA1, Answer ACK
  }
}

void USB_EP0_IN(void) {
  uint8_t len;
  switch(SetupReq) {

    case USB_GET_DESCRIPTOR:
      len = SetupLen >= EP0_SIZE ? EP0_SIZE : SetupLen;
      USB_EP0_copyDescr(len);                     // copy descriptor to Ep0
      SetupLen  -= len;
      pDescr    += len;
      UEP0_T_LEN = len;
      UEP0_CTRL ^= bUEP_T_TOG;                    // switch between DATA0 and DATA1
      break;

    case USB_SET_ADDRESS:
      USB_DEV_AD = USB_DEV_AD & bUDA_GP_BIT | SetupLen;
      UEP0_CTRL  = UEP_R_RES_ACK | UEP_T_RES_NAK;
      break;

    default:
      UEP0_T_LEN = 0;                             // end of transaction
      UEP0_CTRL  = UEP_R_RES_ACK | UEP_T_RES_NAK;
      break;
  }
}

void USB_EP0_OUT(void) {
  #ifdef USB_EP0_DATA_OUT_handler
  if(USB_EP0_DATA_OUT_handler()) {                // class request data stage consumed:
    UEP0_T_LEN = 0;                               // ACK the status stage with a ZLP (DATA1)
    UEP0_CTRL  = bUEP_T_TOG | UEP_R_RES_ACK | UEP_T_RES_ACK;
    return;
  }
  #endif
  UEP0_T_LEN = 0;
  UEP0_CTRL |= UEP_R_RES_ACK | UEP_T_RES_NAK;     // respond Nak
}

// ===================================================================================
// USB Interrupt Service Routine
// ===================================================================================

#pragma save
#pragma nooverlay
void USB_interrupt(void) {   // inline not really working in multiple files in SDCC
  if(UIF_TRANSFER) {
    // Dispatch to service functions
    uint8_t callIndex = USB_INT_ST & MASK_UIS_ENDP;
    switch (USB_INT_ST & MASK_UIS_TOKEN) {
      case UIS_TOKEN_OUT:
        switch (callIndex) {
          case 0: EP0_OUT_callback(); break;
          #ifdef EP1_OUT_callback
          case 1: EP1_OUT_callback(); break;
          #endif
          #ifdef EP2_OUT_callback
          case 2: EP2_OUT_callback(); break;
          #endif
          #ifdef EP3_OUT_callback
          case 3: EP3_OUT_callback(); break;
          #endif
          #ifdef EP4_OUT_callback
          case 4: EP4_OUT_callback(); break;
          #endif
          default: break;
        }
        break;
      case UIS_TOKEN_SOF:
        switch (callIndex) {
          #ifdef EP0_SOF_callback
          case 0: EP0_SOF_callback(); break;
          #endif
          #ifdef EP1_SOF_callback
          case 1: EP1_SOF_callback(); break;
          #endif
          #ifdef EP2_SOF_callback
          case 2: EP2_SOF_callback(); break;
          #endif
          #ifdef EP3_SOF_callback
          case 3: EP3_SOF_callback(); break;
          #endif
          #ifdef EP4_SOF_callback
          case 4: EP4_SOF_callback(); break;
          #endif
          default: break;
        }
        break;
      case UIS_TOKEN_IN:
        switch (callIndex) {
          case 0: EP0_IN_callback(); break;
          #ifdef EP1_IN_callback
          case 1: EP1_IN_callback(); break;
          #endif
          #ifdef EP2_IN_callback
          case 2: EP2_IN_callback(); break;
          #endif
          #ifdef EP3_IN_callback
          case 3: EP3_IN_callback(); break;
          #endif
          #ifdef EP4_IN_callback
          case 4: EP4_IN_callback(); break;
          #endif
          default: break;
        }
        break;
      case UIS_TOKEN_SETUP:
        switch (callIndex) {
          case 0: EP0_SETUP_callback(); break;
          #ifdef EP1_SETUP_callback
          case 1: EP1_SETUP_callback(); break;
          #endif
          #ifdef EP2_SETUP_callback
          case 2: EP2_SETUP_callback(); break;
          #endif
          #ifdef EP3_SETUP_callback
          case 3: EP3_SETUP_callback(); break;
          #endif
          #ifdef EP4_SETUP_callback
          case 4: EP4_SETUP_callback(); break;
          #endif
          default: break;
        }
        break;
    }
    UIF_TRANSFER = 0;                       // clear interrupt flag
  }
    
  // Device mode USB bus reset
  if(UIF_BUS_RST) {
    UEP0_CTRL = UEP_R_RES_ACK | UEP_T_RES_NAK;

    #ifdef USB_RESET_handler
    USB_RESET_handler();                    // custom reset handler
    #endif

    USB_DEV_AD   = 0x00;
    UIF_SUSPEND  = 0;
    UIF_TRANSFER = 0;
    UIF_BUS_RST  = 0;                       // clear interrupt flag
  }
    
  // USB bus suspend / wake up
  if (UIF_SUSPEND) {
    UIF_SUSPEND = 0;
    if ( !(USB_MIS_ST & bUMS_SUSPEND) ) USB_INT_FG = 0xFF;  // clear interrupt flag
  }
}
#pragma restore

// ===================================================================================
// USB Init Function
// ===================================================================================

void USB_init(void) {
  USB_CTRL    = bUC_DEV_PU_EN               // USB internal pull-up enable
              | bUC_INT_BUSY                // Return NAK if USB INT flag not clear
              | bUC_DMA_EN;                 // DMA enable
  UDEV_CTRL   = bUD_PD_DIS                  // Disable UDP/UDM pulldown resistor
              | bUD_PORT_EN;                // Enable port, full-speed

  #if F_CPU < 12000000                      // Set low-speed mode if SysFreq < 12 MHz
  USB_CTRL   |= bUC_LOW_SPEED;
  UDEV_CTRL  |= bUD_LOW_SPEED;
  #endif

  UEP0_DMA    = EP0_ADDR;                   // EP0 data transfer address
  UEP0_CTRL   = UEP_R_RES_ACK               // EP0 Manual flip, OUT transaction returns ACK
              | UEP_T_RES_NAK;              // EP0 IN transaction returns NAK

  #ifdef USB_INIT_handler
  USB_INIT_handler();                       // Custom EP init handler
  #endif

  USB_INT_EN |= bUIE_SUSPEND                // Enable device hang interrupt
              | bUIE_TRANSFER               // Enable USB transfer completion interrupt
              | bUIE_BUS_RST;               // Enable device mode USB bus reset interrupt

  USB_INT_FG |= 0x1F;                       // Clear interrupt flag
  IE_USB      = 1;                          // Enable USB interrupt
  EA          = 1;                          // Enable global interrupts

  UEP0_T_LEN  = 0;                          // Must be zero at start
}
