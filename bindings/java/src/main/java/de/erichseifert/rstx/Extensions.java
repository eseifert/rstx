// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Objects;
import java.util.SequencedMap;

/**
 * Directives and roles written in Java, for {@link ParseOptions.Builder#extensions}: an immutable registry, made with
 * a {@link Builder}. A directive or role registered under a name takes precedence over a standard one.
 *
 * {@snippet :
 * Extensions extensions = Extensions.newBuilder()
 *         .role("shout", context -> {
 *             ExtensionContext.Element literal = context.newElement(NodeKind.LITERAL);
 *             literal.appendText(context.text().toUpperCase(Locale.ROOT));
 *             return List.of(literal);
 *         })
 *         .directive("aside", Directive.newBuilder(context -> {
 *             ExtensionContext.Element box = context.newElement(NodeKind.CONTAINER);
 *             box.addClass("aside");
 *             box.parseContent();
 *             return List.of(box);
 *         }).requiredArguments(1).finalArgumentWhitespace(true).hasContent(true).build())
 *         .build();
 * }
 */
public final class Extensions {
    // The flags of rstx_extensions_add_directive (RSTX_DIRECTIVE_*).
    private static final int FINAL_ARGUMENT_WHITESPACE = 1;
    private static final int CONTENT = 2;

    private final SequencedMap<String, Directive> directives;
    private final SequencedMap<String, Extension> roles;

    private Extensions(Builder builder) {
        directives = Collections.unmodifiableSequencedMap(new LinkedHashMap<>(builder.directives));
        roles = Collections.unmodifiableSequencedMap(new LinkedHashMap<>(builder.roles));
    }

    /** Returns a builder without directives and roles. */
    public static Builder newBuilder() {
        return new Builder();
    }

    /** Returns a builder with these directives and roles, to add or replace some. */
    public Builder toBuilder() {
        Builder builder = new Builder();
        builder.directives.putAll(directives);
        builder.roles.putAll(roles);
        return builder;
    }

    /** Returns the directives by name, an unmodifiable map. */
    public SequencedMap<String, Directive> directives() {
        return directives;
    }

    /** Returns the roles by name, an unmodifiable map. */
    public SequencedMap<String, Extension> roles() {
        return roles;
    }

    /** Sets the directives and roles in the library's parse options; {@code callbacks} keeps their functions. */
    void apply(MemorySegment options, Arena arena, Callbacks callbacks) {
        MemorySegment out = arena.allocate(ADDRESS);
        Native.check(Native.extensionsNew(out));
        MemorySegment registry = out.get(ADDRESS, 0);
        try {
            for (Map.Entry<String, Directive> e : directives.entrySet()) {
                Directive d = e.getValue();
                int flags = (d.finalArgumentWhitespace() ? FINAL_ARGUMENT_WHITESPACE : 0) | (d.hasContent() ? CONTENT : 0);
                MemorySegment name = Native.utf8(arena, e.getKey());
                Native.check(Native.extensionsAddDirective(registry, name, name.byteSize(), d.requiredArguments(),
                        d.optionalArguments(), flags, ExtensionContext.RUN, callbacks.add(d.function())));
            }
            for (Map.Entry<String, Extension> e : roles.entrySet()) {
                MemorySegment name = Native.utf8(arena, e.getKey());
                Native.check(Native.extensionsAddRole(registry, name, name.byteSize(), ExtensionContext.RUN,
                        callbacks.add(e.getValue())));
            }
            Native.check(Native.optionsSetExtensions(options, registry));
        } finally {
            Native.extensionsFree(registry);
        }
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof Extensions e && directives.equals(e.directives) && roles.equals(e.roles);
    }

    @Override
    public int hashCode() {
        return Objects.hash(directives, roles);
    }

    /** Builds {@link Extensions}. A directive or role registered again under the same name replaces the earlier. */
    public static final class Builder {
        private final LinkedHashMap<String, Directive> directives = new LinkedHashMap<>();
        private final LinkedHashMap<String, Extension> roles = new LinkedHashMap<>();

        private Builder() {}

        /** Returns the registry. */
        public Extensions build() {
            return new Extensions(this);
        }

        /** Registers the directive {@code name}. */
        public Builder directive(String name, Directive directive) {
            directives.put(Objects.requireNonNull(name, "name"), Objects.requireNonNull(directive, "directive"));
            return this;
        }

        /** Registers the role {@code name}, whose nodes {@code run} builds. */
        public Builder role(String name, Extension run) {
            roles.put(Objects.requireNonNull(name, "name"), Objects.requireNonNull(run, "run"));
            return this;
        }
    }
}
