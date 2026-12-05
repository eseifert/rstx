/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Prints the library version and checks that the header and the library
 * agree on the ABI revision. Build:
 *   cc version.c $(pkg-config --cflags --libs rstx) -o version */
#include <stdio.h>
#include <rstx.h>

int main(void) {
    uint32_t v = rstx_version();
    printf("rstx %u.%u.%u, ABI %u\n", (unsigned)(v >> 16), (unsigned)((v >> 8) & 0xff),
           (unsigned)(v & 0xff), (unsigned)rstx_abi_version());
    if (rstx_abi_version() != RSTX_ABI_VERSION) {
        fprintf(stderr, "ABI mismatch: header %d, library %u\n", RSTX_ABI_VERSION,
                (unsigned)rstx_abi_version());
        return 1;
    }
    return 0;
}
