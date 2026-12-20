/* SPDX-License-Identifier: GPL-3.0-or-later
 * Copyright (C) 2026 the OpenRSP authors
 *
 * Diagnostics, timebase, self-test and batch execution.
 * Feature levels are controlled by FW_DIAG / FW_DIAG_PROFILE (fw_config.h).
 */
#include "fw_config.h"

#if FW_DIAG > 0

#include "regs.h"
#include "bridge.h"
#include "eeprom.h"
#include "usb.h"
#include "desc.h"
#include "diag.h"
#include "stream.h"

__xdata uint8_t diag_stats[DIAG_STATS_LEN];
__xdata uint8_t diag_info[DIAG_INFO_LEN];
__xdata uint8_t diag_status[DIAG_STATUS_LEN];
#if FW_DIAG >= 2
__xdata uint8_t diag_log[DIAG_LOG_TOTAL];
__xdata uint8_t diag_batch[DIAG_BATCH_BYTES];
#endif

static void put16(__xdata uint8_t *p, uint16_t v)
{
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
}

#if FW_ASM_FAST
/* SDCC trusts a naked function to leave R5/R6/R7 alone; preserve every such register this
 * asm touches so normal C callers (including same-module ones) keep their locals. */
void diag_inc8(uint8_t off) __naked
{
    (void)off;
    __asm
        push ar7
        mov  r7,dpl         ; offset
        mov  dptr,#_diag_stats
        mov  a,dpl
        add  a,r7
        mov  dpl,a
        clr  a              ; CLR A does not touch carry
        addc a,dph
        mov  dph,a
        movx a,@dptr
        inc  a
        movx @dptr,a
        pop  ar7
        ret
    __endasm;
}

void diag_inc16(uint8_t off) __naked
{
    (void)off;
    __asm
        push ar7
        mov  r7,dpl         ; offset
        mov  dptr,#_diag_stats
        mov  a,dpl
        add  a,r7
        mov  dpl,a
        clr  a              ; carry from ADD preserved
        addc a,dph
        mov  dph,a
        movx a,@dptr
        inc  a
        movx @dptr,a
        jnz  asm_inc16_done
        inc  dptr
        movx a,@dptr
        inc  a
        movx @dptr,a
    asm_inc16_done:
        pop  ar7
        ret
    __endasm;
}

uint16_t diag_timer_read(void) __naked
{
    __asm
        push ar6
        push ar7
        mov  r7,0x8C        ; TH0
        mov  r6,0x8A        ; TL0
        mov  a,0x8C
        clr  c
        subb a,r7
        jz   asm_tr_done
        mov  r7,0x8C
        mov  r6,0x8A
    asm_tr_done:
        mov  dpl,r6         ; low byte
        mov  dph,r7         ; high byte
        pop  ar7
        pop  ar6
        ret
    __endasm;
}
#else
void diag_inc8(uint8_t off)
{
    diag_stats[off]++;
}

void diag_inc16(uint8_t off)
{
    __xdata uint8_t *p = &diag_stats[off];
    if (++p[0] == 0)
        p[1]++;
}

uint16_t diag_timer_read(void)
{
    uint8_t h = TH0;
    uint8_t l = TL0;
    if (h != TH0) {
        h = TH0;
        l = TL0;
    }
    return ((uint16_t)h << 8) | l;
}
#endif

#if FW_DIAG >= 2
void diag_log_event(uint8_t type, uint8_t code, uint16_t arg)
{
    uint8_t head = diag_log[0];
    __xdata uint8_t *e;

    if (head >= DIAG_LOG_ENTRIES)
        head = 0;
    e = &diag_log[DIAG_LOG_DATA + (uint16_t)head * DIAG_LOG_ENTRY_SIZE];
    e[0] = type;
    e[1] = code;
    e[2] = (uint8_t)arg;
    e[3] = (uint8_t)(arg >> 8);
    e[4] = diag_stats[DS_TICKS];
    e[5] = diag_stats[DS_TICKS + 1];
    head++;
    if (head >= DIAG_LOG_ENTRIES)
        head = 0;
    diag_log[0] = head;
    if (diag_log[1] < DIAG_LOG_ENTRIES)
        diag_log[1]++;
}
#endif

void diag_error(uint8_t code)
{
    diag_stats[DS_LAST_ERROR] = code;
    if (code == DIAG_ERR_SPI_TIMEOUT)
        diag_inc8(DS_SPI_TIMEOUT);
    else if (code == DIAG_ERR_EEPROM_TIMEOUT)
        diag_inc8(DS_EEPROM_ERR);
    diag_log_event(DIAG_EVT_ERROR, code, 0);
}

#if FW_DIAG_PROFILE
void diag_profile_usb(uint16_t start)
{
    uint16_t d = (uint16_t)(diag_timer_read() - start);
    __xdata uint8_t *p = &diag_stats[DS_MAX_USB_ISR];
    uint16_t cur = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
    if (d > cur) {
        p[0] = (uint8_t)d;
        p[1] = (uint8_t)(d >> 8);
    }
}
#endif

/* Timer0 overflow: extend the 16-bit free-running timer to a 32-bit tick count. */
void isr_timer0(void) __interrupt(1)
{
    if (++diag_stats[DS_TICKS] == 0)
        if (++diag_stats[DS_TICKS + 1] == 0)
            if (++diag_stats[DS_TICKS + 2] == 0)
                ++diag_stats[DS_TICKS + 3];
}

/* Compile-time feature mask and fixed part of the GET_INFO block. */
#define DIAG_FEAT_BASE (DIAG_FEAT_TIMEOUTS | DIAG_FEAT_INFO | DIAG_FEAT_STATS)
#if FW_DIAG >= 2
#define DIAG_FEAT_LEVEL (DIAG_FEAT_LOG | DIAG_FEAT_SELFTEST | DIAG_FEAT_BATCH)
#define DIAG_PACKED_SIZES (DIAG_BATCH_ENTRIES | (DIAG_LOG_ENTRIES << 4))
#define DIAG_LOG_LEN DIAG_LOG_TOTAL
#else
#define DIAG_FEAT_LEVEL 0
#define DIAG_PACKED_SIZES 0
#define DIAG_LOG_LEN 0
#endif
#if FW_EEPROM_WRITE
#define DIAG_FEAT_EE DIAG_FEAT_EEPROM_WRITE
#else
#define DIAG_FEAT_EE 0
#endif
#if FW_DEV
#define DIAG_FEAT_DEV_BIT DIAG_FEAT_DEV
#else
#define DIAG_FEAT_DEV_BIT 0
#endif
#if FW_DIAG_PROFILE
#define DIAG_FEAT_PROF DIAG_FEAT_PROFILE
#else
#define DIAG_FEAT_PROF 0
#endif
#define DIAG_FEAT_TOTAL (DIAG_FEAT_BASE | DIAG_FEAT_LEVEL | DIAG_FEAT_EE | \
                         DIAG_FEAT_DEV_BIT | DIAG_FEAT_PROF)

#if defined(FW_VARIANT_COMMON)
#define DIAG_VARIANT 1
#elif defined(FW_VARIANT_RSP1)
#define DIAG_VARIANT 2
#else
#define DIAG_VARIANT 3
#endif

static __bit timer0_ok;                /* MSi2500's minimal 8051 core may have no Timer0 SFRs */

static __code const uint8_t kInfoFixed[DIAG_INFO_LEN] = {
    DIAG_MAGIC, DIAG_PROTO_VERSION, DIAG_VARIANT,
    (uint8_t)(DIAG_FEAT_TOTAL & 0xFF), (uint8_t)(DIAG_FEAT_TOTAL >> 8),
    0, 0,                                     /* runtime diag_batch address */
    DIAG_PACKED_SIZES, DIAG_LOG_LEN,
    (uint8_t)FW_BCD_DEVICE, (uint8_t)(FW_BCD_DEVICE >> 8), 0
};

void diag_init(void)
{
    uint8_t i;

    for (i = 0; i < DIAG_INFO_LEN; i++)
        diag_info[i] = kInfoFixed[i];
#if FW_DIAG >= 2
    put16(&diag_info[5], (uint16_t)diag_batch);
#else
    put16(&diag_info[5], 0);
#endif

    /* Timer0: mode 1 (16-bit), free-running timebase Fosc/12. Low priority. The MSi2500's
     * minimal 8051 core has the timer SFRs absent (writes read back as zero), so timer-based
     * diagnostics must degrade to "unsupported" instead of failing requests or selftests. */
    TMOD = (uint8_t)((TMOD & 0xF0) | 0x01);
    TH0 = 0;
    TL0 = 0;
    TF0 = 0;
    ET0 = 1;
    TR0 = 1;
    timer0_ok = ((TMOD & 0x0F) == 0x01) && (TR0 != 0);
    if (!timer0_ok) {
        ET0 = 0;
        TR0 = 0;
#if FW_DIAG_PROFILE
        diag_info[4] &= (uint8_t)~(DIAG_FEAT_PROFILE >> 8);
#endif
    }
}

static void diag_build_status(void)
{
    __xdata uint8_t *s = diag_status;
    uint8_t f = 0;
    uint8_t i;

    s[0] = BR_STATUS;
    s[1] = BR_STRAPS;
    s[2] = BR_SPIRX;
    for (i = 0; i < 4; i++) {
        s[3 + i] = gpio_shadow[i];
        s[7 + i] = adcpll_shadow[i];
    }
    if (usb_fullspeed)
        f |= 0x01;
    if (resume_pending)
        f |= 0x02;
    if (ep1_halted)
        f |= 0x04;
    if (remote_wakeup_en)
        f |= 0x08;
    if (stream_active)
        f |= 0x10;
    if (EX0)
        f |= 0x20;
    if (reboot_pending)
        f |= 0x40;
    if (testmode_pending)
        f |= 0x80;
    s[11] = f;
    s[12] = cur_alt;
    s[13] = cur_config;
    s[14] = ep0_state;
    s[15] = ep0_src;
    s[16] = diag_stats[DS_SELFTEST];
    s[17] = diag_stats[DS_LAST_ERROR];
}

#if FW_DIAG >= 2
static uint8_t diag_selftest(uint8_t run)
{
    uint8_t pass = 0;
    uint8_t i;
    uint8_t ok;

    if (run & 0x01) {
        volatile __xdata uint8_t *p = diag_status;
        ok = 1;
        for (i = 0; i < 8; i++) {
            p[i] = 0x55;
            if (p[i] != 0x55)
                ok = 0;
            p[i] = 0xAA;
            if (p[i] != 0xAA)
                ok = 0;
        }
        if (ok)
            pass |= 0x01;
    }
    if (run & 0x02) {
        eeprom_read_byte(0);
        bridge_write(BRW(BR_REG_SPIMODE, SPI_OFF));
        if (!spi_failed)
            pass |= 0x02;
    }
    if (run & 0x04) {
        if (BR_STATUS & BRST_SPI_READY)
            pass |= 0x04;
    }
    if (run & 0x08) {
        if (desc_device[0] == DESC_DEVICE_LEN && desc_device[1] == USB_DT_DEVICE &&
            desc_cfg_hs[2] == DESC_CFG_HS_LEN && desc_str1[1] == USB_DT_STRING)
            pass |= 0x08;
    }
    /* Timer0 is absent on the MSi2500 core (SFR writes read back zero), so bit 0x10 is never
     * reported in run_mask (vendor.c masks it when !timer0_ok); no dead Timer0 test code. */
    return pass;
}

static void diag_batch_exec(void)
{
    uint8_t count = SU_VALL;
    uint8_t i, j;

    if (count == 0 || count > DIAG_BATCH_ENTRIES) {
        diag_error(DIAG_ERR_BATCH);
        ep0_stall();
        return;
    }
    for (i = 0; i < count; i++) {
        __xdata uint8_t *e = &diag_batch[(uint16_t)i * 4];
        uint8_t rb = e[0];
        if ((rb & BR_REG_MASK) == 0x1F) {
            uint8_t cmd = e[1];
            uint8_t mask;
            if (cmd == DIAG_BATCH_WAIT_TUNER)
                mask = BRST_TUNER_IDLE;
            else if (cmd == DIAG_BATCH_WAIT_SPI)
                mask = BRST_SPI_READY;
            else {
                diag_error(DIAG_ERR_BATCH);
                ep0_stall();
                return;
            }
            if (!bridge_wait(mask)) {
                diag_error(cmd == DIAG_BATCH_WAIT_TUNER ? DIAG_ERR_TUNER_TIMEOUT : DIAG_ERR_SPI_TIMEOUT);
                ep0_stall();
                return;
            }
        } else {
            for (j = 0; j < 4; j++)
                brtmp[j] = e[j];
            if (!vendor_wreg_word(brtmp)) {
                ep0_stall();
                return;
            }
        }
    }
    diag_log_event(DIAG_EVT_BATCH, count, 0);
    ep0_ack();
}
#endif /* FW_DIAG >= 2 */

void diag_vendor_request(void)
{
    switch (SU_REQ) {
    case VREQ_DIAG_INFO:
        ep0_in_xdata(diag_info, DIAG_INFO_LEN);
        break;
    case VREQ_DIAG_STATUS:
        diag_build_status();
        ep0_in_xdata(diag_status, DIAG_STATUS_LEN);
        break;
    case VREQ_DIAG_STATS: {
        /* Fresh EP1 TxCSR snapshot at request time: underrun/SENTSTALL are sticky until
         * stream_set_alt() clears them, so count 0->1 transitions; do not write TxCSR back. */
        uint8_t idx, v;
        EA = 0;
        idx = MUSB_INDEX;
        MUSB_INDEX = 1;
        v = MUSB_TXCSR_L;
        MUSB_INDEX = idx;
        EA = 1;
        if ((v & TXCSR_UNDERRUN) && !(diag_stats[DS_EP1_TXCSR] & TXCSR_UNDERRUN))
            diag_inc8(DS_EP1_UNDERRUN);
        diag_stats[DS_EP1_TXCSR] = v;
        ep0_in_xdata(diag_stats, DIAG_STATS_LEN);
        break;
    }
#if FW_DIAG >= 2
    case VREQ_DIAG_LOG:
        if (SU_VAL == 1) {
            diag_log[0] = 0;
            diag_log[1] = 0;
            ep0_ack();
        } else {
            ep0_in_xdata(diag_log, DIAG_LOG_TOTAL);
        }
        break;
    case VREQ_DIAG_SELFTEST: {
        uint8_t req = SU_VALL & 0x1F;
        uint8_t run = req ? req : 0x1F;
        uint8_t pass;
        if (!timer0_ok)
            run &= 0x0F;
        pass = diag_selftest(run);
        diag_stats[DS_SELFTEST] = pass;
        diag_log_event(DIAG_EVT_SELFTEST, pass, run);
        ep0_small[0] = pass;
        ep0_small[1] = run;
        ep0_in_short(2);
        break;
    }
    case VREQ_DIAG_BATCH:
        diag_batch_exec();
        break;
#endif
    default:
        ep0_stall();
        break;
    }
}

#endif /* FW_DIAG > 0 */
