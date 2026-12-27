// SPDX-License-Identifier: GPL-3.0-or-later
// Link through the generated import library and call a local, service-free API.
#include "sdrplay_api.h"

#include <cstring>

int main()
{
    const char *name = sdrplay_api_GetErrorString(sdrplay_api_Success);
    return name && std::strcmp(name, "sdrplay_api_Success") == 0 ? 0 : 1;
}
