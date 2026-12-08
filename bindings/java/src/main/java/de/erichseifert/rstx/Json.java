// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.SequencedMap;

/** Reads the JSON that the library writes for the HTML parts: an object of strings. */
final class Json {
    private final String text;
    private int pos;

    private Json(String text) {
        this.text = text;
    }

    /** Returns the members of a JSON object whose values are strings, in their order. */
    static SequencedMap<String, String> stringObject(String text) {
        Json json = new Json(text);
        LinkedHashMap<String, String> map = new LinkedHashMap<>();
        json.expect('{');
        if (!json.consume('}')) {
            do {
                String key = json.string();
                json.expect(':');
                map.put(key, json.string());
            } while (json.consume(','));
            json.expect('}');
        }
        json.skipSpace();
        if (json.pos != text.length()) {
            throw json.error();
        }
        return Collections.unmodifiableSequencedMap(map);
    }

    private RstxException error() {
        return new RstxException(RstxException.Code.INTERNAL, "unreadable HTML parts at offset " + pos);
    }

    private void skipSpace() {
        while (pos < text.length() && " \t\r\n".indexOf(text.charAt(pos)) >= 0) {
            pos++;
        }
    }

    private boolean consume(char c) {
        skipSpace();
        if (pos < text.length() && text.charAt(pos) == c) {
            pos++;
            return true;
        }
        return false;
    }

    private void expect(char c) {
        if (!consume(c)) {
            throw error();
        }
    }

    private String string() {
        expect('"');
        StringBuilder b = new StringBuilder();
        while (pos < text.length()) {
            char c = text.charAt(pos++);
            if (c == '"') {
                return b.toString();
            }
            if (c != '\\') {
                b.append(c);
                continue;
            }
            if (pos >= text.length()) {
                break;
            }
            char e = text.charAt(pos++);
            switch (e) {
                case '"', '\\', '/' -> b.append(e);
                case 'b' -> b.append('\b');
                case 'f' -> b.append('\f');
                case 'n' -> b.append('\n');
                case 'r' -> b.append('\r');
                case 't' -> b.append('\t');
                case 'u' -> {
                    if (pos + 4 > text.length()) {
                        throw error();
                    }
                    try {
                        b.append((char) Integer.parseInt(text, pos, pos + 4, 16));
                    } catch (NumberFormatException ex) {
                        throw error();
                    }
                    pos += 4;
                }
                default -> throw error();
            }
        }
        throw error();
    }
}
