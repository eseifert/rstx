// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** Converts the library's byte offsets into the UTF-8 source to offsets in UTF-16 code units of the Java string. */
final class Offsets {
    /** For each byte offset (and the end), the offset of its character in UTF-16; null if the source is ASCII. */
    private final int[] table;
    private final int length;

    Offsets(byte[] utf8) {
        length = utf8.length;
        boolean ascii = true;
        for (byte b : utf8) {
            if (b < 0) {
                ascii = false;
                break;
            }
        }
        if (ascii) {
            table = null;
            return;
        }
        table = new int[utf8.length + 1];
        int c = 0;
        for (int i = 0; i < utf8.length; i++) {
            int b = utf8[i] & 0xFF;
            if ((b & 0xC0) == 0x80 && i > 0) {
                table[i] = table[i - 1]; // a continuation byte: in the character before
            } else {
                table[i] = c;
                c += (b & 0xF8) == 0xF0 ? 2 : 1; // a supplementary character takes two code units
            }
        }
        table[utf8.length] = c;
    }

    /** Returns the UTF-16 offset of the byte offset {@code offset}. */
    int toChars(long offset) {
        int o = Math.clamp(offset, 0, length);
        return table == null ? o : table[o];
    }

    /** Returns the UTF-16 column of the start {@code offset} at byte column {@code column} of its line. */
    int column(long offset, long column) {
        return toChars(offset) - toChars(offset - column);
    }
}
