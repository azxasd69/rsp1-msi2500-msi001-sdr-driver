/* SPDX-License-Identifier: GPL-3.0-or-later
 * Copyright (C) 2026 the OpenRSP authors
 *
 * This file is part of OpenRSP.
 *
 * OpenRSP is free software: you can redistribute it and/or modify it under the terms of the
 * GNU General Public License as published by the Free Software Foundation, either version 3 of
 * the License, or (at your option) any later version.
 *
 * OpenRSP is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
 * even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License along with OpenRSP. If
 * not, see <https://www.gnu.org/licenses/>.
 */

/* INT1 = MUSB interrupt. All USB work runs here. */
#include "fw_config.h"
#include "regs.h"
#include "bridge.h"
#include "usb.h"
#include "stream.h"
#include "diag.h"

__bit usb_fullspeed;          /* high speed from boot until the first bus reset says otherwise */
__bit resume_pending;
static __bit suspend_stream;  /* stream was active when suspended: re-arm on resume */

static void usb_resume(void)
{
    /* flag first, then the two shadows unchanged with EA = 0, then reconnect */
    resume_pending = 0;
    EA = 0;
    bridge_write_d(adcpll_shadow);
    bridge_write_d(gpio_shadow);
    EA = 1;
    MUSB_POWER = POWER_CONNECT;
    if (suspend_stream) {                   /* restore packetizer/INT0 after resume */
        suspend_stream = 0;
        stream_start();
    }
    diag_inc8(DS_RESUME);
    diag_log_event(DIAG_EVT_RESUME, 0, 0);
}

static void usb_suspend(void)
{
    suspend_stream = stream_active;         /* remember and stop the stream before sleeping */
    stream_disarm();
#if FW_SUSPEND_WAKE_GPIO
    /* reg 8 = gpio_shadow with GPIO bit 10 = remote_wakeup_en */
    uint8_t b2 = gpio_shadow[2] & ~GPIO_HI_BIT10;
    if (remote_wakeup_en || wake_strap)
        b2 |= GPIO_HI_BIT10;
    EA = 0;
    BR_PORT0 = gpio_shadow[0];
    BR_PORT1 = gpio_shadow[1];
    BR_PORT2 = b2;
    BR_PORT3 = gpio_shadow[3];
#else
    EA = 0;
#endif
    /* reg 3 = adcpll_shadow with ADCPLL_RUN cleared */
    BR_PORT0 = adcpll_shadow[0];
    BR_PORT1 = adcpll_shadow[1] & ~ADCPLL_RUN;
    BR_PORT2 = adcpll_shadow[2];
    BR_PORT3 = adcpll_shadow[3];
    EA = 1;
    resume_pending = 1;
    MUSB_POWER = POWER_SUSPENDM;
    diag_inc8(DS_SUSPEND);
    diag_log_event(DIAG_EVT_SUSPEND, 0, 0);
}

void isr_usb(void) __interrupt(2)
{
    uint8_t iu, it;
#if FW_DIAG_PROFILE
    uint16_t t0;

    t0 = diag_timer_read();
#endif
    iu = MUSB_INTRUSB;                          /* both read-to-clear, read once */
    it = MUSB_INTRTX;

    if ((iu & INTRUSB_RESUME) || resume_pending)
        usb_resume();

    if (iu & INTRUSB_RESET) {                   /* bus reset: reset all protocol state */
        MUSB_INTRTXE_L = INTRTX_EP0;
        MUSB_INTRTXE_H = 0x00;
        MUSB_INTRRXE_L = 0x00;
        MUSB_INTRRXE_H = 0x00;
        MUSB_VPLEN = 0x00;
        usb_fullspeed = !(MUSB_POWER & POWER_HSMODE);
        stream_disarm();
        cur_alt = 0;
        cur_config = 0;
        ep1_halted = 0;
        remote_wakeup_en = 0;               /* USB feature state resets on bus reset */
        resume_pending = 0;
        suspend_stream = 0;
        faddr_pending = 0;
        reboot_pending = 0;
        testmode_pending = 0;
        ep0_reset();
        stream_set_alt(0);
        vendor_reset();
        diag_inc8(DS_RESET);
        diag_log_event(DIAG_EVT_RESET, 0, 0);
    }

    if ((it & INTRTX_EP0) && ep0_service()) {
#if FW_DIAG_PROFILE
        diag_profile_usb(t0);
#endif
        return;                                 /* reboot / test mode: straight out */
    }

    if (iu & INTRUSB_SUSPEND)                   /* applied once per ISR call */
        usb_suspend();

    /* INT1 is edge-triggered: serve EP0 events that arrived meanwhile */
    while (MUSB_INTRTX & INTRTX_EP0)
        if (ep0_service()) {
#if FW_DIAG_PROFILE
            diag_profile_usb(t0);
#endif
            return;
        }
#if FW_DIAG_PROFILE
    diag_profile_usb(t0);
#endif
}
