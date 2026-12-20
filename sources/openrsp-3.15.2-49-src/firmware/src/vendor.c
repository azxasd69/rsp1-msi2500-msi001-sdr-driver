/* SPDX-License-Identifier: GPL-3.0-or-later
 * Copyright (C) 2026 the OpenRSP authors
 *
 * This file is part of OpenRSP.
 *
 * OpenRSP is free software: you can redistribute it and/or modify it under the terms of
 * the GNU General Public License as published by the Free Software Foundation, either version 3 of
 * the License, or (at your option) any later version.
 *
 * OpenRSP is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
 * even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License along with OpenRSP. If
 * not, see <https://www.gnu.org/licenses/>.
 */

/* Vendor requests. Dispatch on bRequest only. */
#include "fw_config.h"
#include "regs.h"
#include "bridge.h"
#include "eeprom.h"
#include "stream.h"
#include "usb.h"
#include "diag.h"

/* The last tuner r3 word (sync bits included), re-sent before every r2. The valid flag
 * covers r2 before any r3 since boot: then only r2 is sent. The order shows on the tuner's
 * serial bus (logic analyser). */
#define TUNER_R2 2
#define TUNER_R3 3

static __data uint8_t tuner_r3_word[4];
static __bit tuner_r3_valid;
static __bit privileged_unlocked;

void vendor_reset(void)
{
    tuner_r3_valid = 0;
    privileged_unlocked = 0;
#if FW_DIAG > 0
    diag_stats[DS_FLAGS] &= ~0x01u;
#endif
}

static uint8_t require_unlock(void)
{
    if (privileged_unlocked)
        return 1;
    diag_error(DIAG_ERR_LOCKED);
    return 0;
}

void vreq_reboot(void)
{
    BOOTSEL = SU_VALL & 1;
    reboot_pending = 1;                         /* disconnect + soft reset after the status stage */
    diag_log_event(DIAG_EVT_REBOOT, SU_VALL & 1, 0);
    ep0_ack();
}

static void copy4(__data uint8_t *dst, __data uint8_t *src)
{
    dst[0] = src[0];
    dst[1] = src[1];
    dst[2] = src[2];
    dst[3] = src[3];
}

/* Apply one 32-bit bridge word (regbyte, data[7:0], data[15:8], data[23:16]) with all WREG
 * side effects: tuner reg3 cache/reg2 replay, CTRL force bit, reg3/reg8 shadows and the
 * 384-format packet trailer. Used by both vendor 0x41 and the diagnostics batch. Returns
 * 0 on timeout (after diag_error). */
uint8_t vendor_wreg_word(__data uint8_t *w)
{
    uint8_t r = w[0] & BR_REG_MASK;

    if (r == BR_REG_TUNER) {
        uint8_t n = w[1] & TUNER_REG_MASK;
        if (n == TUNER_R3) {
            copy4(tuner_r3_word, w);
            tuner_r3_valid = 1;
            return 1;
        }
        if (!bridge_wait(BRST_TUNER_IDLE)) {
            diag_error(DIAG_ERR_TUNER_TIMEOUT);
            return 0;
        }
          if (n == TUNER_R2 && tuner_r3_valid) {
              /* Only the 4-byte port write needs EA=0; waiting with EA=1 keeps INT0 alive. */
              EA = 0;
              bridge_write_d(tuner_r3_word);
              EA = 1;
              if (!bridge_wait(BRST_XFER_DONE) || !bridge_wait(BRST_TUNER_IDLE)) {
                  diag_error(DIAG_ERR_TUNER_TIMEOUT);
                  return 0;
              }
          }
          EA = 0;
          bridge_write_d(w);
          EA = 1;
      } else {
          uint8_t t384 = (uint8_t)(r == BR_REG_PKTFMT && (w[1] & PKTFMT_384_MASK) == PKTFMT_384);
          if (r == BR_REG_CTRL)
              w[1] |= BR_CTRL_FORCE;
          if (t384) {
              /* 384-sample format: mark the buffers while the packetizer is gated, then write
               * the format register; each short EA=0 section holds only its XDATA writes. */
              PKTBUF_GATE = 0;
              EA = 0;
              PKTBUF_LAST(0) = PKTBUF_TRAILER;
              PKTBUF_LAST(1) = PKTBUF_TRAILER;
              PKTBUF_LAST(2) = PKTBUF_TRAILER;
              PKTBUF_LAST(3) = PKTBUF_TRAILER;
              EA = 1;
          }
          EA = 0;
          bridge_write_d(w);
          EA = 1;
          if (t384)
              PKTBUF_GATE = 1;
          if (r == BR_REG_ADCPLL || r == BR_REG_GPIO) {   /* shadow without the sync bits */
              __data uint8_t *sh = r == BR_REG_ADCPLL ? adcpll_shadow : gpio_shadow;
              copy4(sh, w);
              sh[0] = r;
          }
      }
    return 1;
}

static void vreq_wreg(void)
{
    if (!vendor_wreg_word(&setup.b[2])) {
        ep0_stall();
        return;
    }
    ep0_ack();
}

#if FW_FE != FW_FE_NONE
/* reg 8 = gpio_shadow with the path's GPIO bit at its active level, SPI engine on, the
 * expander frame, SPI engine off, then the bit forced to the inactive level. The
 * shadow itself is not changed. `mask` is the bit in data[15:8] (C002); `active` = mask for an
 * active-high line, 0 for an active-low line. */
static void vreq_fe(uint8_t mask, uint8_t active)
{
    copy4(brtmp, gpio_shadow);
    brtmp[2] = (brtmp[2] & ~mask) | active;
    bridge_write_d(brtmp);
    bridge_write(BRW(BR_REG_SPIMODE, SPI_ON));
    fe_frame(SU_IDXL, SU_VAL);
    bridge_write(BRW(BR_REG_SPIMODE, SPI_OFF));
    brtmp[2] ^= mask;
    bridge_write_d(brtmp);
    ep0_ack();
}
#endif

/* Vendor requests use device recipient only: RT is 0x40 (OUT) or 0xC0 (IN). */
static uint8_t vendor_needs_in(uint8_t req)
{
    if (req == VREQ_RDREG || req == VREQ_EEPROM_READ || req == VREQ_FNADDR)
        return 1;
    if (req >= VREQ_DIAG_INFO && req <= VREQ_DIAG_SELFTEST)
        return req != VREQ_DIAG_LOG || SU_VAL != 1;
    return 0;
}

static void vendor_bad_request(void)
{
    diag_inc8(DS_UNKNOWN_REQ);
    diag_error(DIAG_ERR_UNKNOWN_REQ);
    ep0_stall();
}

void vendor_request(void)
{
    uint8_t req = SU_REQ;

    diag_inc16(DS_VENDOR_REQ);
    if ((SU_RT & 0x7F) != USB_RT_VENDOR_OUT ||
        ((SU_RT & 0x80) != 0) != (vendor_needs_in(req) != 0) ||
        (SU_LEN != 0 && (SU_RT & 0x80) == 0 &&
         req != VREQ_XDATA_WRITE && req != VREQ_EEPROM_WRITE)) {
        vendor_bad_request();
        return;
    }
#if FW_DIAG > 0
    if (req >= VREQ_DIAG_FIRST && req <= VREQ_DIAG_LAST) {
        diag_vendor_request();
        return;
    }
#endif
    if (req == VREQ_UNLOCK) {
        if (SU_VAL == (uint16_t)(FW_UNLOCK_COOKIE & 0xFFFFu) &&
            SU_IDX == (uint16_t)(FW_UNLOCK_COOKIE >> 16)) {
            privileged_unlocked = 1;
#if FW_DIAG > 0
            diag_stats[DS_FLAGS] |= 0x01u;
#endif
            diag_log_event(DIAG_EVT_UNLOCK, 0, 0);
            ep0_ack();
        } else {
            diag_error(DIAG_ERR_LOCKED);
            ep0_stall();
        }
        return;
    }
    if (req == VREQ_LOCK) {
        privileged_unlocked = 0;
#if FW_DIAG > 0
        diag_stats[DS_FLAGS] &= ~0x01u;
#endif
        diag_log_event(DIAG_EVT_LOCK, 0, 0);
        ep0_ack();
        return;
    }
    /* High-frequency requests stay in counters only; notable ones go to the event log. */
    if (req == VREQ_START || req == VREQ_STOP || req == VREQ_EEPROM_WRITE || req >= VREQ_FE)
        diag_log_event(DIAG_EVT_VENDOR, req, SU_VAL);

    switch (req) {
    case VREQ_REBOOT:
        if (!require_unlock()) {
            ep0_stall();
            break;
        }
        vreq_reboot();
        break;
    case VREQ_WREG:
        vreq_wreg();
        break;
    case VREQ_RDREG: {                          /* wIndex = byte offset; no range check, so the
                                                 * host can read any XDATA from C000 up */
        __xdata uint8_t *p = (__xdata uint8_t *)(BR_BASE + SU_IDX);
        ep0_small[0] = p[0];
        ep0_small[1] = p[1];
        ep0_small[2] = p[2];
        ep0_small[3] = p[3];
        ep0_in_short(4);
        break;
    }
    case VREQ_START:                            /* ignored at full speed */
        if (!usb_fullspeed)
            stream_start();
        ep0_ack();
        break;
    case VREQ_XDATA_WRITE:                      /* wValue = XDATA address */
        if (!require_unlock()) {
            ep0_stall();
            break;
        }
        if (!SU_LEN) {                          /* wLength 0: ACK at once */
            ep0_ack();
            break;
        }
        ep0_ptr = (__xdata uint8_t *)SU_VAL;
        ep0_out_start(SU_LEN);
        break;
    case VREQ_STOP:                             /* the next INT0 stops */
        if (!usb_fullspeed)
            stop_req = 1;
        ep0_ack();
        break;
    case VREQ_EEPROM_READ:                      /* SPI engine on in ep0_in_start */
        ep0_src = EP0_SRC_EEPROM;
        ep0_eeaddr = SU_VAL;
        ep0_in_start(SU_LEN);
        break;
#if FW_EEPROM_WRITE
    case VREQ_EEPROM_WRITE:                     /* wValue = EEPROM address */
        if (!require_unlock()) {
            ep0_stall();
            break;
        }
        if (!SU_LEN) {                          /* wLength 0: ACK, no bridge write, no state */
            ep0_ack();
            break;
        }
        bridge_write(BRW(BR_REG_SPIMODE, SPI_ON));
        ep0_src = EP0_SRC_EEWRITE;
        ep0_eeaddr = SU_VAL;
        ep0_out_start(SU_LEN);
        break;
#endif
    case VREQ_FNADDR:                           /* the true USB address */
        ep0_small[0] = MUSB_FADDR;
        ep0_in_short(1);
        break;
#if FW_FE == FW_FE_SINGLE
    case VREQ_FE:                               /* GPIO bit 11, active low */
        vreq_fe(GPIO_HI_BIT11, 0);
        break;
#elif FW_FE == FW_FE_DUAL
    case VREQ_FE_A:                             /* GPIO bit 11, active low */
        vreq_fe(GPIO_HI_BIT11, 0);
        break;
    case VREQ_FE_B:                             /* GPIO bit 10, active high */
        vreq_fe(GPIO_HI_BIT10, GPIO_HI_BIT10);
        break;
#endif
    default:
        vendor_bad_request();
        break;
    }
}
