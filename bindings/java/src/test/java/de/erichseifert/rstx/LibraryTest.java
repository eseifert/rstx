// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.Locale;
import java.util.Set;
import org.junit.jupiter.api.Test;

class LibraryTest {
    @Test
    void loadedFrom() {
        // CI sets where the library must come from, such as "bundled" for a jar with the libraries.
        String expected = System.getenv("RSTX_TEST_LOADED_FROM");
        if (expected != null && !expected.isEmpty()) {
            assertEquals(expected, Native.loadedFrom());
        }
        assertTrue(Set.of("property", "environment", "bundled", "system").contains(Native.loadedFrom()));
    }

    @Test
    void platform() {
        String os = System.getProperty("os.name").toLowerCase(Locale.ROOT);
        String platform = BundledLibrary.platform().orElseThrow();
        assertTrue(platform.startsWith(os.startsWith("mac") ? "macos-" : os.startsWith("win") ? "windows-" : "linux-"),
                platform);
        assertTrue(platform.matches("(linux|macos|windows)-(x86_64|aarch64)(-musl)?"), platform);
    }
}
