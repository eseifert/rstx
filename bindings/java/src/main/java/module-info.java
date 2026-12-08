// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

/**
 * Fast, safe reStructuredText parsing and conversion: the Java binding of rstx, over its C library {@code librstx}
 * with the Foreign Function and Memory API.
 *
 * <p>The module calls native code, so applications enable that for it with
 * {@code --enable-native-access=de.erichseifert.rstx} (or {@code ALL-UNNAMED} on the class path).
 */
module de.erichseifert.rstx {
    exports de.erichseifert.rstx;
}
