// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.List;
import java.util.Optional;

/**
 * The tree of a document, read from the binary format of {@code rstx_document_serialize} ({@code
 * docs/serialization.md} in rstx's sources).
 */
record Tree(Node root, List<TargetName> names) {
    /** The index that stands for no node or string. */
    private static final int NONE = -1;

    private static RstxException unreadable(String what) {
        return new RstxException(RstxException.Code.INTERNAL, "unreadable document tree: " + what);
    }

    private static int index(int i, int count, String what) {
        if (Integer.compareUnsigned(i, count) >= 0) {
            throw unreadable(what);
        }
        return i;
    }

    static Tree decode(byte[] data, Offsets offsets) {
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        if (data.length < 48 || !new String(data, 0, 8, StandardCharsets.US_ASCII).equals("RSTXTREE")) {
            throw unreadable("no header");
        }
        int version = buf.getInt(8);
        if (version != Native.SERIAL_BINARY_VERSION) {
            throw unreadable("version " + Integer.toUnsignedString(version));
        }
        long headerSize = Integer.toUnsignedLong(buf.getInt(12));
        long nodeSize = Integer.toUnsignedLong(buf.getInt(16));
        long attrSize = Integer.toUnsignedLong(buf.getInt(20));
        long nodeCount = Integer.toUnsignedLong(buf.getInt(24));
        long attrCount = Integer.toUnsignedLong(buf.getInt(28));
        long itemCount = Integer.toUnsignedLong(buf.getInt(32));
        long stringCount = Integer.toUnsignedLong(buf.getInt(36));
        long stringBytes = Integer.toUnsignedLong(buf.getInt(40));
        long nameCount = Integer.toUnsignedLong(buf.getInt(44));
        if (headerSize < 48 || nodeSize < 48 || attrSize < 16 || nodeCount == 0) {
            throw unreadable("record sizes");
        }
        // The layout in 64 bits, as counts times sizes may not fit an int.
        long nodesAt = headerSize;
        long attrsAt = nodesAt + nodeCount * nodeSize;
        long itemsAt = attrsAt + attrCount * attrSize;
        long namesAt = itemsAt + itemCount * 4;
        long tableAt = namesAt + nameCount * 12;
        long textAt = tableAt + stringCount * 8;
        if (textAt + stringBytes > data.length) {
            throw unreadable("size");
        }

        String[] strings = new String[(int) stringCount];
        for (int i = 0; i < strings.length; i++) {
            long start = Integer.toUnsignedLong(buf.getInt((int) tableAt + 8 * i));
            long n = Integer.toUnsignedLong(buf.getInt((int) tableAt + 8 * i + 4));
            if (start + n > stringBytes) {
                throw unreadable("string");
            }
            strings[i] = new String(data, (int) (textAt + start), (int) n, StandardCharsets.UTF_8);
        }

        String[] items = new String[(int) itemCount];
        for (int i = 0; i < items.length; i++) {
            items[i] = strings[index(buf.getInt((int) itemsAt + 4 * i), strings.length, "string index")];
        }

        // Attributes of types this package knows; attrIndex maps each record to its place in these arrays.
        String[] attrNames = new String[(int) attrCount];
        AttributeValue[] attrValues = new AttributeValue[(int) attrCount];
        int[] attrIndex = new int[(int) attrCount + 1];
        int kept = 0;
        for (int i = 0; i < attrCount; i++) {
            attrIndex[i] = kept;
            int at = (int) (attrsAt + i * attrSize);
            String name = strings[index(buf.getInt(at), strings.length, "string index")];
            int type = buf.getInt(at + 4);
            int a = buf.getInt(at + 8);
            int b = buf.getInt(at + 12);
            AttributeValue value = switch (type) {
                case 0 -> new AttributeValue.Str(strings[index(a, strings.length, "string index")]);
                case 1 -> {
                    long from = Integer.toUnsignedLong(a);
                    long n = Integer.toUnsignedLong(b);
                    if (from + n > items.length) {
                        throw unreadable("list");
                    }
                    yield new AttributeValue.Strings(List.of(Arrays.copyOfRange(items, (int) from, (int) (from + n))));
                }
                case 2 -> new AttributeValue.Int(Integer.toUnsignedLong(a) | (long) b << 32);
                case 3 -> new AttributeValue.Bool(a != 0);
                case 4 -> AttributeValue.None.INSTANCE;
                default -> null; // a type of a later version
            };
            if (value != null) {
                attrNames[kept] = name;
                attrValues[kept] = value;
                kept++;
            }
        }
        attrIndex[(int) attrCount] = kept;

        Node[] nodes = new Node[(int) nodeCount];
        int[] links = new int[nodes.length * 3]; // parent, first child, next sibling
        for (int i = 0; i < nodes.length; i++) {
            int at = (int) (nodesAt + i * nodeSize);
            links[3 * i] = buf.getInt(at + 8);
            links[3 * i + 1] = buf.getInt(at + 12);
            links[3 * i + 2] = buf.getInt(at + 16);
            int text = buf.getInt(at + 20);
            long start = Integer.toUnsignedLong(buf.getInt(at + 24));
            long count = Integer.toUnsignedLong(buf.getInt(at + 28));
            if (start + count > attrCount) {
                throw unreadable("attributes");
            }
            long spanStart = Integer.toUnsignedLong(buf.getInt(at + 32));
            long spanEnd = Integer.toUnsignedLong(buf.getInt(at + 36));
            Span span = new Span(offsets.toChars(spanStart), offsets.toChars(spanEnd), buf.getInt(at + 40),
                    offsets.column(spanStart, Integer.toUnsignedLong(buf.getInt(at + 44))));
            nodes[i] = new Node(buf.getInt(at + 4), text == NONE ? "" : strings[index(text, strings.length,
                    "string index")], attrNames, attrValues, attrIndex[(int) start], attrIndex[(int) (start + count)],
                    span);
        }
        for (int i = 0; i < nodes.length; i++) {
            Node n = nodes[i];
            n.parent = link(nodes, links[3 * i]);
            n.firstChild = link(nodes, links[3 * i + 1]);
            n.nextSibling = link(nodes, links[3 * i + 2]);
        }
        for (Node n : nodes) {
            if (n.nextSibling != null) {
                n.nextSibling.previousSibling = n;
            } else if (n.parent != null) {
                n.parent.lastChild = n;
            }
        }

        TargetName[] names = new TargetName[(int) nameCount];
        for (int i = 0; i < names.length; i++) {
            int at = (int) namesAt + 12 * i;
            int id = buf.getInt(at + 8);
            names[i] = new TargetName(strings[index(buf.getInt(at), strings.length, "string index")],
                    buf.getInt(at + 4) != 0,
                    id == NONE ? Optional.empty() : Optional.of(strings[index(id, strings.length, "string index")]));
        }
        return new Tree(nodes[0], List.of(names));
    }

    private static Node link(Node[] nodes, int i) {
        return i == NONE ? null : nodes[index(i, nodes.length, "node index")];
    }
}
