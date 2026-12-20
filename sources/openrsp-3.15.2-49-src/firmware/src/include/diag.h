/* SPDX-License-Identifier: GPL-3.0-or-later
 * Copyright (C) 2026 the OpenRSP authors
 *
 * Diagnostics, timeouts and self-test for the OpenRSP bridge firmware.
 *
 * Levels (FW_DIAG, see fw_config.h):
 *   0 - no diagnostic module: timeout errors are counted nowhere, 0x4C..0x51 are not routed;
 *   1 - GET_INFO / GET_STATUS / GET_STATS + Timer0 tick counter;
 *   2 - adds event log (GET_LOG), SELF_TEST and BATCH.
 * FW_DIAG_PROFILE additionally enables INT1 duration profiling into stats.max_usb_isr.
 *
 * Vendor requests 0x4C..0x51:
 *   0x4C GET_INFO     12-byte info block
 *   0x4D GET_STATUS   18-byte snapshot diag_status[]
 *   0x4E GET_STATS    24-byte counters block diag_stats[]
 *   0x4F GET_LOG      32-byte log blob diag_log[]; wValue==1 clears the log
 *   0x50 SELF_TEST    wValue = test mask, returns [passed_mask, run_mask]
 *   0x51 BATCH        wValue = entry count (1..7); entries written via 0x44 to diag_batch[]
 */
#ifndef DIAG_H
#define DIAG_H

#include <stdint.h>

#define VREQ_DIAG_FIRST     0x4C
#define VREQ_DIAG_INFO      0x4C
#define VREQ_DIAG_STATUS    0x4D
#define VREQ_DIAG_STATS     0x4E
#define VREQ_DIAG_LOG       0x4F
#define VREQ_DIAG_SELFTEST  0x50
#define VREQ_DIAG_BATCH     0x51
#define VREQ_DIAG_LAST      0x51

#define DIAG_MAGIC          0xD1
#define DIAG_PROTO_VERSION  0x01

#define DIAG_INFO_LEN       12
#define DIAG_STATUS_LEN     18
#define DIAG_STATS_LEN      24
#define DIAG_LOG_ENTRIES    5
#define DIAG_LOG_ENTRY_SIZE 6
#define DIAG_LOG_DATA       2
#define DIAG_LOG_TOTAL      (DIAG_LOG_DATA + DIAG_LOG_ENTRIES * DIAG_LOG_ENTRY_SIZE)
#define DIAG_BATCH_ENTRIES  7
#define DIAG_BATCH_BYTES    (DIAG_BATCH_ENTRIES * 4)

/* GET_INFO feature bits */
#define DIAG_FEAT_TIMEOUTS     0x0001
#define DIAG_FEAT_INFO         0x0002
#define DIAG_FEAT_STATS        0x0004
#define DIAG_FEAT_LOG          0x0008
#define DIAG_FEAT_SELFTEST     0x0010
#define DIAG_FEAT_BATCH        0x0020
#define DIAG_FEAT_EEPROM_WRITE 0x0040
#define DIAG_FEAT_DEV          0x0080
#define DIAG_FEAT_PROFILE      0x0100

/* diag_stats[] offsets (all little-endian) */
#define DS_TICKS        0   /* u32: Timer0 overflow ticks (65536 machine cycles each) */
#define DS_EP0_SETUP    4   /* u16: SETUP packets handled */
#define DS_VENDOR_REQ   6   /* u16: vendor requests seen */
#define DS_STD_REQ      8   /* u16: standard requests seen */
#define DS_RESET        10  /* u8 */
#define DS_SUSPEND      11  /* u8 */
#define DS_RESUME       12  /* u8 */
#define DS_SPI_TIMEOUT  13  /* u8: SPI XFER_DONE timeouts */
#define DS_EP0_STALL    14  /* u8: EP0 STALL responses */
#define DS_UNKNOWN_REQ  15  /* u8: unknown bRequest */
#define DS_EEPROM_ERR   16  /* u8: EEPROM timeouts */
#define DS_LAST_ERROR   17  /* u8: DIAG_ERR_* */
#define DS_SELFTEST     18  /* u8: last self-test passed mask */
#define DS_FLAGS        19  /* u8: bit0 = privileged unlock session active */
#define DS_MAX_USB_ISR  20  /* u16: max INT1 duration in Timer0 ticks */
#define DS_EP1_TXCSR    22  /* u8: last sampled EP1 TxCSR low byte (underrun/FIFO/stall bits) */
#define DS_EP1_UNDERRUN 23  /* u8: ISO underrun episodes observed (underrun bit 0->1) */

/* Error codes */
#define DIAG_ERR_NONE            0
#define DIAG_ERR_SPI_TIMEOUT     1
#define DIAG_ERR_EEPROM_TIMEOUT  2
#define DIAG_ERR_TUNER_TIMEOUT   3
#define DIAG_ERR_BATCH           4
#define DIAG_ERR_UNKNOWN_REQ     5
#define DIAG_ERR_SPI_READY       6
#define DIAG_ERR_LOCKED          7

/* Log event types */
#define DIAG_EVT_RESET     1
#define DIAG_EVT_SUSPEND   2
#define DIAG_EVT_RESUME    3
#define DIAG_EVT_VENDOR    4
#define DIAG_EVT_ERROR     5
#define DIAG_EVT_SELFTEST  6
#define DIAG_EVT_BATCH     7
#define DIAG_EVT_REBOOT    8
#define DIAG_EVT_STD       9
#define DIAG_EVT_UNLOCK    10
#define DIAG_EVT_LOCK      11

/* Batch command codes (entry regbyte&0x1F == 0x1F, e[1] == cmd) */
#define DIAG_BATCH_WAIT_TUNER 0x00
#define DIAG_BATCH_WAIT_SPI   0x01

#if FW_DIAG == 0

#define diag_init()                    ((void)0)
#define diag_vendor_request()          ((void)0)
#define diag_inc8(off)                 ((void)(off))
#define diag_inc16(off)                ((void)(off))
#define diag_error(code)               ((void)(code))
#define diag_log_event(type, code, arg) ((void)0)
#define diag_profile_usb(start)        ((void)0)
#define diag_timer_read()              ((uint16_t)0)

#else /* FW_DIAG 1..2 */

/* ISR prototype must be visible where the vectors are emitted (main.c includes this header). */
void isr_timer0(void) __interrupt(1);

extern __xdata uint8_t diag_stats[DIAG_STATS_LEN];
extern __xdata uint8_t diag_info[DIAG_INFO_LEN];
extern __xdata uint8_t diag_status[DIAG_STATUS_LEN];

void diag_init(void);
void diag_vendor_request(void);
void diag_inc8(uint8_t off);
void diag_inc16(uint8_t off);
void diag_error(uint8_t code);
uint16_t diag_timer_read(void);

#if FW_DIAG >= 2
extern __xdata uint8_t diag_log[DIAG_LOG_TOTAL];
extern __xdata uint8_t diag_batch[DIAG_BATCH_BYTES];
void diag_log_event(uint8_t type, uint8_t code, uint16_t arg);
#else
#define diag_log_event(type, code, arg) ((void)0)
#endif

#if FW_DIAG_PROFILE
void diag_profile_usb(uint16_t start);
#else
#define diag_profile_usb(start) ((void)0)
#endif

#endif /* FW_DIAG */

#endif
