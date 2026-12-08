# rstx for Java

Fast, safe reStructuredText parsing and conversion: the Java binding of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown (GitHub Flavored Markdown, CommonMark or MyST), plain text, JSON and pseudo-XML. It also reads a single-document subset of Sphinx.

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

`ParseOptions` and `RenderOptions` are immutable and made with builders, as `java.net.http.HttpRequest` is: `rawEnabled(true)`, `maxNodes(10_000)`, `dialect(Dialect.SPHINX)` (the single-document Sphinx subset), `tags("html")`, `mathOutput(MathOutput.MATHML)` and the others; `defaults()` gives the defaults and `toBuilder()` a builder to change options. Values the library refuses, such as a negative limit, throw `IllegalArgumentException`s. Input the parser refuses (too large, or not UTF-8) throws an `RstxException` with a `code()`. Problems in the document itself are no exceptions: they are system messages in the tree and `Diagnostic`s.

`Document.root()` copies the tree from the library into immutable `Node`s once, with `children()`, `descendants()` and `ancestors()` as lists and streams, and attribute values as the records of the sealed interface `AttributeValue` (`Str`, `Strings`, `Int`, `Bool`, `None`), for `switch` patterns. Nodes stay valid after the document is closed. Offsets in spans and diagnostics count UTF-16 code units of `Document.source()`, so that `source().substring(span.start(), span.end())` is a node's source. A `Document` is `AutoCloseable`; without `close()`, the garbage collector frees the library's document later (a `Cleaner`). Documents and nodes may be used from several threads at once.

The defaults are safe for untrusted input: no files are read, `raw` is disabled, resources are limited, and HTML only links to harmless URLs.

## Requirements

Java 22 or later, for the Foreign Function and Memory API, and the C library `librstx` of the same version, for example installed with [cargo-c](https://github.com/lu-zero/cargo-c) from rstx's sources:

```sh
cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local
```

The package loads the file that the system property `rstx.library` or the environment variable `RSTX_LIBRARY` names, or else the library `rstx` from `java.library.path` (which includes `LD_LIBRARY_PATH` on Linux) or from where the operating system finds libraries. As it calls native code, enable that for its module, or for the class path:

```sh
java --enable-native-access=de.erichseifert.rstx ...   # on the module path
java --enable-native-access=ALL-UNNAMED ...            # on the class path
```

Without the option, Java warns once when the library is loaded.

## Building and testing

The package is built with Maven:

```sh
RSTX_LIBRARY=/usr/local/lib/librstx.so mvn test
mvn package
```
