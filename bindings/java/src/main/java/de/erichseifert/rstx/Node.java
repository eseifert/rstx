// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Collections;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Objects;
import java.util.Optional;
import java.util.SequencedMap;
import java.util.Spliterator;
import java.util.Spliterators;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;

/**
 * A node of a document's tree: an element, or text (of kind {@link NodeKind#TEXT}). Nodes are immutable copies of the
 * library's, made by {@link Document#root()}, and stay valid after the document is closed. They may be used from
 * several threads at once.
 *
 * {@snippet :
 * root.descendants()
 *         .filter(n -> n.kind() == NodeKind.REFERENCE)
 *         .forEach(n -> System.out.println(n.asText() + " " + n.attribute("refuri").orElse(null)));
 * }
 */
public final class Node {
    final int kindCode;
    final String text;
    // The attributes are the slice [attrFrom, attrTo) of arrays shared by the nodes of the tree.
    private final String[] attrNames;
    private final AttributeValue[] attrValues;
    private final int attrFrom;
    private final int attrTo;
    private final Span span;

    // Links, set by the decoder while it builds the tree.
    Node parent;
    Node firstChild;
    Node lastChild;
    Node previousSibling;
    Node nextSibling;

    private List<Node> children;
    private SequencedMap<String, AttributeValue> attributes;

    Node(int kindCode, String text, String[] attrNames, AttributeValue[] attrValues, int attrFrom, int attrTo,
            Span span) {
        this.kindCode = kindCode;
        this.text = text;
        this.attrNames = attrNames;
        this.attrValues = attrValues;
        this.attrFrom = attrFrom;
        this.attrTo = attrTo;
        this.span = span;
    }

    /** Returns the node's kind, {@link NodeKind#UNKNOWN} for a kind of a newer library. */
    public NodeKind kind() {
        return NodeKind.of(kindCode);
    }

    /** Returns docutils' name of the node's kind (its tag name), such as {@code paragraph}, or {@code #text}. */
    public String tagName() {
        NodeKind kind = kind();
        return kind != NodeKind.UNKNOWN ? kind.tagName() : Rstx.kindName(kindCode);
    }

    /** Returns whether the node is text. */
    public boolean isText() {
        return kindCode == NodeKind.TEXT.code;
    }

    /** Returns the text of a text node, and an empty string for elements. */
    public String text() {
        return text;
    }

    /**
     * Returns the value of the attribute {@code name}, as docutils' {@code node[name]}, if the node has it. The
     * {@code toString()} of a string value is the string.
     */
    public Optional<AttributeValue> attribute(String name) {
        Objects.requireNonNull(name, "name");
        for (int i = attrFrom; i < attrTo; i++) {
            if (attrNames[i].equals(name)) {
                return Optional.of(attrValues[i]);
            }
        }
        return Optional.empty();
    }

    /**
     * Returns the attributes of the node, an unmodifiable map in the order they were set (empty lists included).
     */
    public SequencedMap<String, AttributeValue> attributes() {
        SequencedMap<String, AttributeValue> map = attributes;
        if (map == null) {
            LinkedHashMap<String, AttributeValue> copy = LinkedHashMap.newLinkedHashMap(attrTo - attrFrom);
            for (int i = attrFrom; i < attrTo; i++) {
                copy.put(attrNames[i], attrValues[i]);
            }
            attributes = map = Collections.unmodifiableSequencedMap(copy);
        }
        return map;
    }

    /** Returns where the node is in the source. The children of an inline element have its span. */
    public Span span() {
        return span;
    }

    /** Returns the node's parent, empty for the root. */
    public Optional<Node> parent() {
        return Optional.ofNullable(parent);
    }

    /** Returns the node's first child, if it has children. */
    public Optional<Node> firstChild() {
        return Optional.ofNullable(firstChild);
    }

    /** Returns the node's last child, if it has children. */
    public Optional<Node> lastChild() {
        return Optional.ofNullable(lastChild);
    }

    /** Returns the node's previous sibling, if it has one. */
    public Optional<Node> previousSibling() {
        return Optional.ofNullable(previousSibling);
    }

    /** Returns the node's next sibling, if it has one. */
    public Optional<Node> nextSibling() {
        return Optional.ofNullable(nextSibling);
    }

    /** Returns the node's children, an unmodifiable list. */
    public List<Node> children() {
        List<Node> list = children;
        if (list == null) {
            int n = 0;
            for (Node c = firstChild; c != null; c = c.nextSibling) {
                n++;
            }
            Node[] array = new Node[n];
            n = 0;
            for (Node c = firstChild; c != null; c = c.nextSibling) {
                array[n++] = c;
            }
            children = list = List.of(array);
        }
        return list;
    }

    /** Returns the node's descendants in document order (pre-order), without the node itself. */
    public Stream<Node> descendants() {
        Iterator<Node> iterator = new Iterator<>() {
            private Node next = firstChild;

            @Override
            public boolean hasNext() {
                return next != null;
            }

            @Override
            public Node next() {
                Node n = next;
                if (n == null) {
                    throw new NoSuchElementException();
                }
                if (n.firstChild != null) {
                    next = n.firstChild;
                } else {
                    Node c = n;
                    while (c != Node.this && c.nextSibling == null) {
                        c = c.parent;
                    }
                    next = c == Node.this ? null : c.nextSibling;
                }
                return n;
            }
        };
        return StreamSupport.stream(Spliterators.spliteratorUnknownSize(iterator,
                Spliterator.ORDERED | Spliterator.NONNULL | Spliterator.IMMUTABLE | Spliterator.DISTINCT), false);
    }

    /** Returns the node's ancestors, its parent first. */
    public Stream<Node> ancestors() {
        return Stream.iterate(parent, Objects::nonNull, n -> n.parent);
    }

    /** Returns the text of the node and its descendants, joined, as docutils' {@code astext()} of most nodes. */
    public String asText() {
        if (isText()) {
            return text;
        }
        StringBuilder b = new StringBuilder();
        descendants().forEach(n -> b.append(n.text));
        return b.toString();
    }

    /** Returns the text of a text node, and the tag name in angle brackets for an element. */
    @Override
    public String toString() {
        return isText() ? text : "<" + tagName() + ">";
    }
}
