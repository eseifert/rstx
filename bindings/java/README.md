# rstx for Java

Fast, safe reStructuredText parsing and conversion: the Java binding of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown (GitHub Flavored Markdown, CommonMark or MyST), LaTeX, Typst, DocBook, OpenDocument text, manual pages, plain text, JSON, docutils' XML and pseudo-XML. It also reads a single-document subset of Sphinx.

> **Preview:** this package is released with rstx's version, but its API may still change in a minor release, also after rstx 1.0, until it has users outside the project. Feedback on it is welcome.

```java
import de.erichseifert.rstx.*;

String html = Rstx.convert("Hello, *world*!\n", Format.HTML);

ParseOptions options = ParseOptions.newBuilder().languageCode("de").smartQuotes(SmartQuotes.ON).build();
try (Document doc = Document.parse(text, options)) {
    doc.diagnostics().forEach(System.err::println);
    doc.root().descendants()
            .filter(n -> n.kind() == NodeKind.REFERENCE)
            .forEach(n -> System.out.println(n.asText() + " " + n.attribute("refuri").orElse(null)));
    String page = doc.render(Format.HTML_PAGE, RenderOptions.newBuilder().initialHeaderLevel(1).build());
}
```

`ParseOptions` and `RenderOptions` are immutable and made with builders, as `java.net.http.HttpRequest` is: `rawEnabled(true)`, `maxNodes(10_000)`, `dialect(Dialect.SPHINX)` (the single-document Sphinx subset), `tags("html")`, `mathOutput(MathOutput.MATHML)` and the others; `defaults()` gives the defaults and `toBuilder()` a builder to change options. Values out of range, such as a negative limit, throw `IllegalArgumentException`s where they are set. Input the parser refuses (too large, or not UTF-8) throws an `RstxException` with a `code()`. Problems in the document itself are no exceptions: they are system messages in the tree and `Diagnostic`s.

`Document.root()` copies the tree from the library into immutable `Node`s once, with `children()`, `descendants()` and `ancestors()` as lists and streams, and attribute values as the records of the sealed interface `AttributeValue` (`Str`, `Strings`, `Int`, `Bool`, `None`), for `switch` patterns. Nodes stay valid after the document is closed. Offsets in spans and diagnostics count UTF-16 code units of `Document.source()`, so that `source().substring(span.start(), span.end())` is a node's source. A `Document` is `AutoCloseable`; without `close()`, the garbage collector frees the library's document later (a `Cleaner`). Documents and nodes may be used from several threads at once.

The defaults are safe for untrusted input: no files are read, `raw` is disabled, resources are limited, and HTML only links to harmless URLs. To let directives such as `include` read files, and the HTML writer embed images (`embedImages(true)`), give them a `FileResolver`, a function that opens a file as an `InputStream`; `FileResolver.below(root)` reads the files below a directory on any file system (a ZIP file's too) and refuses paths that lead out of it, also through symbolic links:

```java
FileResolver files = FileResolver.below(Path.of("docs"));
try (Document doc = Document.parse(text, ParseOptions.newBuilder().files(files).build())) {
    String html = doc.render(Format.HTML, RenderOptions.newBuilder().files(files).embedImages(true).build());
}
```

The resolver's `NoSuchFileException`, `AccessDeniedException`, `SecurityException` (the host does not allow the file) and other `IOException`s become messages in the document; other exceptions are thrown again once the library returns. `fileRoot(dir)` instead lets the library read the files below a directory itself, with paths relative to the working directory, as docutils opens them.

In the Sphinx dialect, rstx knows Sphinx's directives and roles (`code-block`, `versionadded`, `glossary`, `only`, Python object descriptions, `:ref:`, ...). It never reads `conf.py`: tags are an option, and references to other documents go to an `XrefResolver` of yours:

```java
XrefResolver resolver = ref -> ref.kind().equals("doc")
        ? Optional.of(XrefTarget.of(ref.target() + ".html"))
        : Optional.empty(); // shown as text
ParseOptions options = ParseOptions.newBuilder().dialect(Dialect.SPHINX).tags("html").xrefs(resolver).build();
```

Python docstrings in reStructuredText or in the Google and NumPy conventions are converted as Sphinx's napoleon converts them, with its settings in `DocstringOptions`, and parsed in the Sphinx dialect unless the parse options set another; spans and diagnostics point into the docstring:

```java
DocstringOptions napoleon = DocstringOptions.newBuilder().style(DocstringStyle.GOOGLE).useRtype(false).build();
try (Document doc = Document.parseDocstring(docstring, napoleon, ParseOptions.defaults())) { ... }
```

Directives and roles can be written in Java. An `Extension` builds elements with its `ExtensionContext` and returns those that take the place of the directive or role; an `ExtensionException` becomes a system message of its level, and other exceptions are thrown again once the parse returns:

```java
Extensions extensions = Extensions.newBuilder()
        .role("shout", context -> List.of(context.newElement(NodeKind.LITERAL)
                .appendText(context.text().toUpperCase(Locale.ROOT))))
        .directive("aside", Directive.newBuilder(context -> {
            var box = context.newElement(NodeKind.CONTAINER).addClass("aside");
            box.appendChild(context.newElement(NodeKind.PARAGRAPH).parseInline(context.arguments().getFirst()));
            return List.of(box.parseContent());
        }).requiredArguments(1).finalArgumentWhitespace(true).hasContent(true).build())
        .build();
Document doc = Document.parse("Say :shout:`hello`.\n", ParseOptions.newBuilder().extensions(extensions).build());
```

## Installation

The package is `de.erichseifert.rstx:rstx` on Maven Central, from rstx 0.3.3 on; its versions are those of rstx's releases:

```xml
<dependency>
  <groupId>de.erichseifert.rstx</groupId>
  <artifactId>rstx</artifactId>
  <version>0.4.2</version>
</dependency>
```

```kotlin
implementation("de.erichseifert.rstx:rstx:0.4.2")   // Gradle
```

Its files are signed with the rstx release signing key, `2348585F27A677866E3F2B8345D70D6056793B02` (see [SECURITY.md](../../SECURITY.md)).

## Requirements

Java 22 or later, for the Foreign Function and Memory API. The jar on Maven Central bundles the C library `librstx` for Linux (x86_64 and aarch64, with glibc or musl, as on Alpine Linux), macOS (x86_64 and Apple silicon) and Windows (x86_64). When the package is first used, it copies the library for the platform (with `libgcc_s` on musl) into a new temporary directory, readable only by the user, and loads it from there; on Linux and macOS it deletes the copy right away, while Windows does not allow that for a loaded library, so the copy stays there.

On other platforms, or to use another build, install the C library of the same version, for example with [cargo-c](https://github.com/lu-zero/cargo-c) from rstx's sources:

```sh
cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local
```

The package loads the file that the system property `rstx.library` or the environment variable `RSTX_LIBRARY` names, or else its bundled library, or else the library `rstx` from `java.library.path` (which includes `LD_LIBRARY_PATH` on Linux) or from where the operating system finds libraries. As it calls native code, enable that for its module, or for the class path:

```sh
java --enable-native-access=de.erichseifert.rstx ...   # on the module path
java --enable-native-access=ALL-UNNAMED ...            # on the class path
```

Without the option, Java warns once when the library is loaded.

## Building and testing

The package is built with Maven; a jar built from the sources bundles no library unless `natives/PLATFORM/` has one, listed in `natives/PLATFORM/index` (`python3 -I scripts/java_natives.py WHEEL_DIR` copies them from Python wheels):

```sh
RSTX_LIBRARY=/usr/local/lib/librstx.so mvn test
mvn package
```
