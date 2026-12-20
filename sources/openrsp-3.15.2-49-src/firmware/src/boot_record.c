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

/* EEPROM boot record at byte 0. Only a valid identity record is applied; a timeout or an
 * implausible record keeps the compiled-in defaults. */
#include "fw_config.h"
#include "regs.h"
#include "eeprom.h"
#include "desc.h"

static __code const uint8_t kDefaultSerial[10] = {
    '0', '0', '0', '0', '0', '0', '0', '0', '0', '1'
};

static void restore_default_serial(void)
{
    uint8_t i;
    for (i = 0; i < 10; i++)
        desc_str1[DESC_STR1_SERIAL + 2 * i] = kDefaultSerial[i];
}

void boot_record(void)
{
    uint8_t i;
    uint8_t ok;
    uint8_t id[4];
    uint16_t vid, pid;
    uint8_t sig = eeprom_read_byte(EE_BOOT_SIG);

    if (spi_failed || sig != EE_BOOT_SIG_ID)
        return;

    for (i = 0; i < 4; i++) {
        id[i] = eeprom_read_byte(EE_BOOT_ID + i);
        if (spi_failed)
            return;
    }
    vid = (uint16_t)id[0] | ((uint16_t)id[1] << 8);
    pid = (uint16_t)id[2] | ((uint16_t)id[3] << 8);
    if (vid == 0x0000u || vid == 0xFFFFu || pid == 0x0000u || pid == 0xFFFFu)
        return;

    /* Stream serial digits directly into the descriptor (saves 10 DSEG bytes); restore the
     * compiled-in default if any read fails or the data is implausible. */
    ok = 1;
    for (i = 0; i < 10; i++) {
        uint8_t c = eeprom_read_byte(EE_BOOT_SERIAL + i);
        if (spi_failed) {
            restore_default_serial();
            return;
        }
        desc_str1[DESC_STR1_SERIAL + 2 * i] = c;
        if (c < 0x21 || c > 0x7E)
            ok = 0;
    }
    if (!ok) {
        restore_default_serial();
        return;
    }

    for (i = 0; i < 4; i++)
        desc_device[DESC_DEV_ID + i] = id[i];
}
