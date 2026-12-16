# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

# Tests of the gem, which run the C ABI end to end. Run them with the
# library built by cargo-c:
#   RSTX_LIBRARY=.../librstx.so rake test

require "json"
require "minitest/autorun"
require "open3"
require "pathname"
require "rbconfig"
require "stringio"
require "tmpdir"
require "rstx"

class ConvertTest < Minitest::Test
  def test_one_call_conversions
    assert_equal "<main>\n<p>Hi <em>there</em></p>\n</main>\n", Rstx.to_html("Hi *there*\n")
    assert_equal "Hi *there*\n", Rstx.to_markdown("Hi *there*\n")
    assert_equal "Hi there\n", Rstx.to_text("Hi *there*\n")
    tree = JSON.parse(Rstx.convert("Hi\n", :json))
    # The json gem writes the module as it writes any object.
    assert_equal '["Rstx"]', JSON.generate([Rstx])
    assert_equal 1, tree["schema_version"]
    assert_equal "paragraph", tree["document"]["children"][0]["type"]
    assert_includes Rstx.convert("Hi\n".b, :pseudoxml), "<paragraph>"
    assert Rstx.convert("Hi\n", :xml).end_with?("<paragraph>Hi</paragraph></document>")
    assert Rstx.parse("Hi\n").render(:xml,
                                     xml_indents: true).end_with?("\n    <paragraph>Hi</paragraph>\n</document>\n")
    assert_includes Rstx.convert("Name\n====\n\nSee https://example.org.\n", :man), '.TH "Name"'
    page = Rstx.parse("See https://example.org.\n").render(:man, man_macro_references: true)
    assert_includes page, ".UR \\%https://\\:example\\:.org\n"
    assert_includes Rstx.convert("Hi\n", :docbook), "<para>Hi</para>"
    assert Rstx.convert("Hi *there*\n", :typst).end_with?("\nHi #emph[there]\n")
    assert_equal "Hi\n", Rstx.parse("Hi\n").render(:typst, typst_preamble: false)
  end

  def test_latex
    src = "Title\n=====\n\n.. contents::\n\nSection\n-------\n\nText [Knuth84]_.\n"
    latex = Rstx.convert(src, :latex)
    assert latex.start_with?("\\documentclass[a4paper]{article}\n")
    assert_includes latex, "\n\\tableofcontents\n"
    doc = Rstx.parse(src, citations_by_writer: true)
    latex = doc.render(:xetex, latex_documentclass: "report", latex_bibtex: %w[alpha refs])
    assert latex.start_with?("\\documentclass[a4paper]{report}\n")
    assert_includes latex, "\\cite{Knuth84}"
    assert_includes latex, "\\bibliographystyle{alpha}\n\\bibliography{refs}"
  end

  def test_odt_is_binary
    package = Rstx.convert("Hi\n", :odt)
    assert_equal Encoding::BINARY, package.encoding
    assert package.start_with?("PK\x03\x04".b)
    package = Rstx.parse("Hi\n\n.. comment\n").render(:odt, odt_creator: "Me", odt_date: Time.at(0))
    assert_includes package, "<dc:creator>Me</dc:creator><text:p>comment".b
  end

  def test_text_is_utf8
    assert_equal Encoding::UTF_8, Rstx.to_html("Grüße\n").encoding
    assert_includes Rstx.to_text("Grüße\n".encode(Encoding::ISO_8859_1)), "Grüße"
  end

  def test_format_names
    assert_equal Rstx.convert("Hi\n", :html_page), Rstx.convert("Hi\n", "html-page")
    error = assert_raises(ArgumentError) { Rstx.convert("Hi\n", :pdf) }
    assert_match(/unknown format :pdf/, error.message)
  end

  def test_safe_by_default
    html = Rstx.to_html("`x <javascript:alert(1)>`_\n\n.. raw:: html\n\n   <script>x</script>\n")
    refute_includes html.sub("alert", ""), "javascript:"
    refute_includes html, "<script>"
  end

  def test_invalid_input
    error = assert_raises(Rstx::InputError) { Rstx.parse("ok\xff".b) }
    assert_kind_of Rstx::Error, error
    assert_equal :invalid_utf8, error.status
    assert_operator Rstx::InputError, :<, Rstx::Error
    assert_operator Rstx::FileNotAllowedError, :<, Rstx::Error
    assert_operator Rstx::ExtensionError, :<, Rstx::Error
    assert_equal Rstx::Level::WARNING, Rstx::ExtensionError.new("x", level: :warning).level
    assert_raises(ArgumentError) { Rstx::ExtensionError.new("x", level: :loud) }
    assert_empty Rstx.parse("*x\n", report_level: :none).root.each_descendant("system_message").to_a
    assert_equal 1, Rstx.parse("*x\n", report_level: :warning).root.each_descendant("system_message").count
    assert_includes error.message, "UTF-8"
    assert_equal "ok\u{fffd}", Rstx.parse("ok\xff".b, lossy_utf8: true).root.text
    assert_raises(Rstx::InputError) { Rstx.parse("x" * 100, max_input_bytes: 10) }
    assert_raises(TypeError) { Rstx.parse(42) }
  end

  def test_library_version
    assert_match(/\A\d+\.\d+\.\d+\z/, Rstx.library_version)
    assert_equal ENV.fetch("RSTX_LIBRARY", Rstx.library_path), Rstx.library_path
    # The glue to the library is the gem's own.
    assert_raises(NameError) { Rstx::Native }
    # Text converts implicitly, as in core methods; symbols are no text.
    source = Struct.new(:to_str).new("*x*\n")
    assert_includes Rstx.to_html(source), "<em>x</em>"
    assert_raises(TypeError) { Rstx.parse(:text) }
  end
end

class DocumentTest < Minitest::Test
  def test_tree
    doc = Rstx.parse("Title\n=====\n\n.. _target:\n\nSome *text*.\n")
    root = doc.root
    assert_equal "document", root.name
    assert_equal "Title", root["title"]
    title, target, para = root.children
    assert_equal "Title", title.text
    assert_equal "target", target["refid"]
    assert_equal ["target"], para["ids"]
    assert_equal [], para["classes"]
    assert_nil para["refuri"]
    assert_equal ["#text", "emphasis", "#text"], para.map(&:name)
    assert_equal "Some ", para.first.text
    assert para.first.text?
    refute para.text?
    assert_equal root, para.parent
    assert_equal [root], para.ancestors
    assert_equal 6, para.line
    assert_equal "Some *text*.", doc.source.byteslice(para.span)
  end

  def test_nodes_are_containers_of_children
    doc = Rstx.parse("A `b <https://b.org>`_ and *c*.\n\n- one\n- two\n")
    para, bullets = doc.root.to_a
    assert_equal 2, doc.root.size
    assert_equal 2, bullets.count
    assert_equal %w[#text reference target #text emphasis #text], para.map(&:name)
    reference = para.children[1]
    assert_equal "https://b.org", reference["refuri"]
    assert_equal "https://b.org", reference[:refuri]
    assert reference.key?("refuri")
    refute reference.key?(:refid)
    assert_equal "none", reference.fetch("refid", "none")
    assert_equal "refid!", reference.fetch("refid") { |name| "#{name}!" }
    assert_raises(KeyError) { reference.fetch("refid") }
    # As in docutils, every element has the five lists, empty by default.
    lists = { "ids" => [], "classes" => [], "names" => [], "dupnames" => [], "backrefs" => [] }
    assert_equal lists.merge("name" => "b", "refuri" => "https://b.org"), reference.attributes
    assert_equal %w[ids classes names dupnames backrefs name refuri], reference.attributes.keys
    assert reference.key?("ids")
    assert_equal [], reference["ids"]
    refute para.first.key?("ids")
    assert_empty para.first.attributes
    assert_equal(["https://b.org"], doc.root.each_node(:reference).map { |n| n["refuri"] })
    assert_equal %w[one two], bullets.each_node("list_item").map(&:text)
    assert_equal %w[one two], bullets.each_descendant("#text").map(&:text)
    assert_equal "A ", para.each_node("#text").first.text
    assert_kind_of Enumerator, para.each
    assert_raises(ArgumentError) { para.each_node(:no_such_kind).to_a }
    assert_equal 0...31, para.span
    assert_equal reference, para.children[1]
    assert_equal 1, [reference, para.children[1]].uniq.size
    assert_equal "#<Rstx::Node paragraph #{para.id}>", para.inspect
  end

  def test_target_names
    doc = Rstx.parse(".. _a:\n\nSection\n=======\n\nText\n-----\n\n`Text`_\n\nText\n----\n")
    assert_equal [Rstx::TargetName.new(name: "a", explicit: true, id: "a"),
                  Rstx::TargetName.new(name: "section", explicit: false, id: "section"),
                  Rstx::TargetName.new(name: "text", explicit: false, id: nil)], doc.target_names
    assert doc.target_names.first.explicit?
  end

  def test_nodes_keep_the_document_alive
    node = Rstx.parse("Some text.\n").root.first
    GC.start
    assert_equal "Some text.", node.text
  end

  def test_close
    node = nil
    value = Rstx.parse("Hi\n") do |doc|
      node = doc.root
      assert_equal "document", node.name
      refute doc.closed?
      :done
    end
    assert_equal :done, value
    assert node.document.closed?
    assert_raises(Rstx::ClosedError) { node.name }
    assert_raises(Rstx::ClosedError) { node.document.root }
    assert_nil node.document.close
  end

  def test_close_while_rendering_in_another_thread
    doc = Rstx.parse("Some *text*.\n" * 2000)
    renders = Array.new(4) do
      Thread.new do
        doc.render
      rescue Rstx::ClosedError
        nil
      end
    end
    doc.close
    renders.each(&:join)
    assert doc.closed?
  end

  def test_diagnostics
    diagnostic, = Rstx.parse("*oops\n").diagnostics
    assert_equal Rstx::Level::WARNING, diagnostic.level
    assert_equal :warning, diagnostic.severity
    assert_equal 1, diagnostic.line
    assert_nil diagnostic.source
    assert_equal 0...1, diagnostic.span
    assert_equal "Inline emphasis start-string without end-string.", diagnostic.message
  end

  def test_options
    doc = Rstx.parse("\"Hallo\"\n\n.. note:: x\n", language_code: "de", smart_quotes: true)
    html = doc.render
    assert_includes html, "„Hallo“"
    assert_includes html, "Bemerkung"
    assert_equal "unknown keyword: :no_such_option",
                 assert_raises(ArgumentError) { Rstx.parse("x\n", no_such_option: 1) }.message
    assert_equal "tab_width: expected an Integer, got String",
                 assert_raises(TypeError) { Rstx.parse("x\n", tab_width: "8") }.message
    assert_equal "raw_enabled: expected true or false, got 1",
                 assert_raises(TypeError) { Rstx.parse("x\n", raw_enabled: 1) }.message
    assert_match(/\Areport_level: /, assert_raises(ArgumentError) { Rstx.parse("x\n", report_level: 9) }.message)
    assert_includes Rstx.parse(".. versionadded:: 1.0\n", dialect: :sphinx).render, "Added in version 1.0."
    assert_includes Rstx.parse(".. versionadded:: 1.0\n", dialect: "sphinx").render, "Added in version 1.0."
    assert_match(/\Adialect: expected one of :docutils, :sphinx/,
                 assert_raises(ArgumentError) { Rstx.parse("x\n", dialect: :markdown) }.message)
    dated = Rstx.parse(".. |d| date:: %Y-%m-%d %H\n\n|d|\n", date: Time.utc(2026, 12, 7, 12)).root.to_a.last
    assert_equal "2026-12-07 12", dated.text
    assert_equal "1970", Rstx.parse(".. |d| date:: %Y\n\n|d|\n", date: 0).root.to_a.last.text
    assert_includes Rstx.parse("Use ``x``.\n").render(flavor: :sphinx),
                    '<code class="docutils literal notranslate"><span class="pre">x</span></code>'
    assert_includes Rstx.parse(":math:`x^2`\n").render(math_output: :mathml), "<msup>"
    assert_raises(ArgumentError) { Rstx.parse("x\n").render(math_output: :mathml, mathjax_url: "https://m.example/") }
    assert_includes Rstx.parse(".. note:: N\n").render(profile: :qt), '<table class="admonition note"'
    draft = ".. only:: draft\n\n   Draft.\n"
    assert_includes Rstx.parse(draft, dialect: :sphinx, tags: %w[html draft]).render, "Draft."
    refute_includes Rstx.parse(draft, dialect: :sphinx, tags: []).render, "Draft."
    refute_includes Rstx.parse("A `b\n", dialect: :sphinx).render, 'class="system-message"'
    assert_includes Rstx.parse("A `b\n", dialect: :sphinx, keep_warnings: true).render, 'class="system-message"'
    assert_includes Rstx.parse("A `b`.\n", default_role: "literal").render(:pseudoxml), "<literal>"
  end

  def test_xrefs
    asked = []
    xrefs = lambda do |domain, kind, target, title|
      asked << [domain, kind, target, title]
      case target
      when "elsewhere" then ["other.html#elsewhere", "Elsewhere"]
      when "pkg.f" then "api.html#pkg.f"
      end
    end
    src = ":ref:`elsewhere`, :ref:`Mine <elsewhere>`, :func:`pkg.f`, :ref:`missing`\n"
    doc = Rstx.parse(src, dialect: :sphinx, xrefs: xrefs)
    html = doc.render
    assert_includes html, 'href="other.html#elsewhere"'
    assert_includes html, ">Elsewhere<"
    assert_includes html, ">Mine<"
    assert_includes html, 'href="api.html#pkg.f"'
    assert_equal [%w[std ref elsewhere] + [nil], %w[std ref elsewhere Mine], %w[py func pkg.f] + [nil],
                  %w[std ref missing] + [nil]], asked
    assert_equal ["undefined label: 'missing'"], doc.diagnostics.map(&:message)
  end

  def test_xref_errors_are_raised_after_the_parse
    calls = 0
    resolver = lambda do |*|
      calls += 1
      raise ArgumentError, "bad resolver"
    end
    error = assert_raises(ArgumentError) { Rstx.parse(":ref:`a` :ref:`b`\n", dialect: :sphinx, xrefs: resolver) }
    assert_equal "bad resolver", error.message
    # The resolver is not called again once it failed.
    assert_equal 1, calls
  end

  def test_jumps_do_not_leave_callbacks
    # A throw cannot unwind the library's frames: it fails in the callback.
    result = catch(:done) do
      assert_raises(UncaughtThrowError) do
        Rstx.parse(":ref:`a`\n", dialect: :sphinx, xrefs: ->(*) { throw :done, :thrown })
      end
      :returned
    end
    assert_equal :returned, result
  end

  def test_node_limit
    src = (0...300).map { |i| "S#{i}\n#{'=' * 8}\n\n.. contents::\n\n" }.join
    assert_includes Rstx.parse(src).diagnostics.last.message, "node limit"
    refute_includes Rstx.parse(src, max_nodes_per_input_byte: 0).diagnostics.map(&:message).join(" "), "node limit"
  end

  def test_html_parts
    doc = Rstx.parse("Title\n=====\n\nSome *text*.\n")
    parts = doc.html_parts(initial_header_level: 3)
    assert_equal "Title", parts[:title]
    assert_equal "<p>Some <em>text</em>.</p>\n", parts[:body]
    assert_equal doc.render(:html_page, initial_header_level: 3), parts[:whole]
    assert parts[:html_body].start_with?("<main id=\"title\">\n<h1 class=\"title\">Title</h1>")
  end

  def test_render_options
    doc = Rstx.parse("Title\n=====\n\nIntro.\n\nSection\n-------\n\nText.\n")
    page = doc.render(:html_page, initial_header_level: 3, stylesheet_links: ["a.css"])
    assert_includes page, "<h3>Section</h3>"
    assert_includes page, 'href="a.css"'
    assert_raises(ArgumentError) { doc.render(no_such_option: 1) }
    assert_includes Rstx.parse(".. note:: x\n").render(:myst), "```{note}"
  end
end

class FilesTest < Minitest::Test
  def test_reader
    requests = []
    files = lambda do |path, directive|
      requests << [path, directive]
      case path
      when "part.rst" then "Included *text*.\n"
      when "stream.rst" then StringIO.new("Streamed *text*.\n")
      when "secret.rst" then raise Rstx::FileNotAllowedError
      when "locked.rst" then raise Errno::EACCES, path
      when "none.rst" then nil
      else raise Errno::ENOENT, path
      end
    end
    src = %w[part stream missing none secret locked].map { |name| ".. include:: #{name}.rst\n\n" }.join
    tree = Rstx.parse(src, files: files).render(:pseudoxml)
    assert_equal 2, tree.scan("<emphasis>").size
    assert_includes tree, "No such file or directory: 'missing.rst'"
    assert_includes tree, "No such file or directory: 'none.rst'"
    assert_includes tree, "Access not allowed: 'secret.rst'"
    assert_includes tree, "Permission denied: 'locked.rst'"
    assert_equal %w[part.rst include], requests.first
  end

  def test_reader_errors_become_messages
    tree = Rstx.parse(".. include:: x.rst\n", files: ->(*) { raise "disk on fire" }).render(:pseudoxml)
    assert_includes tree, "disk on fire"
  end

  def test_large_streams_stop_at_the_limit
    reads = 0
    io = Object.new
    io.define_singleton_method(:read) do |size|
      reads += 1
      "x" * size
    end
    doc = Rstx.parse(".. include:: big.rst\n", files: ->(*) { io }, max_input_bytes: 1 << 20)
    assert_includes doc.render(:pseudoxml), "big.rst"
    assert_operator reads, :<=, 20
  end

  def test_exceptions_that_are_not_standard_errors_are_raised_after_the_parse
    assert_raises(Interrupt) { Rstx.parse(".. include:: x.rst\n", files: ->(*) { raise Interrupt }) }
  end

  def test_file_root
    Dir.mktmpdir do |root|
      File.write(File.join(root, "part.rst"), "From *disk*.\n")
      # Relative paths are relative to the document's source.
      tree = Rstx.parse(".. include:: part.rst\n", file_root: Pathname(root),
                                                   source_name: File.join(root, "doc.rst")).render(:pseudoxml)
      assert_includes tree, "<emphasis>"
    end
  end

  def test_embedded_images
    requests = []
    files = lambda do |path, directive|
      requests << [path, directive]
      raise Errno::ENOENT, path unless path == "dot.png"

      "\x89PNG".b
    end
    doc = Rstx.parse(".. image:: dot.png\n\n.. image:: gone.png\n")
    html = doc.render(embed_images: true, files: files)
    assert_includes html, '<img alt="dot.png" src="data:image/png;base64,iVBORw==" />'
    assert_includes html, "Cannot embed image &quot;gone.png&quot;:\n  [Errno 2] No such file or directory: 'gone.png'"
    assert_equal [%w[dot.png image], %w[gone.png image]], requests
    assert_includes doc.html_parts(embed_images: true, files: files)[:body], "data:image/png"
    # Without files, nothing is read.
    assert_includes doc.render(embed_images: true), 'src="dot.png"'
  end

  def test_embedded_images_below_a_root
    Dir.mktmpdir do |root|
      image = File.join(File.realpath(root), "dot.svg")
      File.write(image, '<svg xmlns="http://www.w3.org/2000/svg"/>')
      uri = "file://#{'/' unless image.start_with?('/')}#{image}"
      doc = Rstx.parse(".. image:: #{uri}\n   :loading: embed\n")
      assert_equal "<main>\n<svg xmlns=\"http://www.w3.org/2000/svg\" />\n</main>\n", doc.render(file_root: root,
                                                                                                 safe: false)
    end
  end
end

class ExtensionTest < Minitest::Test
  def test_directives_and_roles
    extensions = Rstx::Extensions.new
    extensions.directive("aside", optional_arguments: 1, final_argument_whitespace: true, has_content: true) do |cx|
      raise Rstx::ExtensionError.new("No aside.", level: Rstx::Level::WARNING) if cx.arguments == ["fail"]

      box = cx.new_element(:container)
      cx.add_class(box, "aside")
      cx.set_attribute(box, "kind", cx.option("kind")) if cx.option("kind")
      cx.arguments.each { |title| cx.parse_inline(box, title) }
      cx.parse_content(box)
    end
    extensions.role("shout") { |cx| cx.append_text(cx.new_element(:literal), cx.text.upcase) }
    extensions.role("broken") { raise ArgumentError, "oops" }
    extensions.role("returns") { return [] }
    src = ".. aside:: A *title*\n   :kind: tip\n\n   Say :shout:`hi`.\n\n.. aside:: fail\n\n:broken:`x` :returns:`y`\n"
    doc = Rstx.parse(src, extensions: extensions)
    tree = doc.render(:pseudoxml)
    assert_includes tree, '<container classes="aside" kind="tip">'
    assert_includes tree, "<emphasis>"
    assert_includes tree, "HI"
    messages = doc.diagnostics.map(&:message)
    assert_includes messages, "No aside."
    assert_includes messages, "ArgumentError: oops"
    assert_includes messages, "LocalJumpError: unexpected return"
  end

  def test_contexts_are_valid_only_during_their_call
    kept = nil
    extensions = Rstx::Extensions.new.role("keep") do |cx|
      kept = cx
      nil
    end
    Rstx.parse(":keep:`x`\n", extensions: extensions)
    assert_raises(Rstx::ClosedError) { kept.text }
  end

  def test_remaining_bytes
    seen = []
    extensions = Rstx::Extensions.new
    extensions.directive("budget") { |cx| seen << cx.remaining_bytes and nil }
    extensions.role("budget") { |cx| seen << cx.remaining_bytes and nil }
    Rstx.parse(".. budget::\n\n:budget:`x`\n", extensions: extensions, max_nodes: 1000)
    # At most 256 bytes for each of the 1000 nodes, less those made.
    assert_equal 2, seen.size
    seen.each { |remaining| assert_includes((900 * 256)..(1000 * 256), remaining) }
  end

  def test_blocks_are_required
    assert_raises(ArgumentError) { Rstx::Extensions.new.role("x") }
  end
end

class DocstringTest < Minitest::Test
  def test_parse_docstring
    text = "Sum.\n\n    Args:\n        a (int): The first.\n    Returns:\n        int: The sum.\n"
    doc = Rstx.parse_docstring(text)
    html = doc.render
    assert_includes html, "Parameters"
    assert_includes html, "The first."
    # Positions point into the docstring.
    paragraph = doc.root.find { |node| node.name == "paragraph" }
    assert_equal "Sum.", text.byteslice(paragraph.span)
    rest = Rstx.parse_docstring("A `b`.", style: :rest, dialect: :docutils)
    assert_includes rest.render(:pseudoxml), "<title_reference>"
    assert_raises(ArgumentError) { Rstx.parse_docstring("x", style: :markdown) }
    numpy = Rstx.parse_docstring("Sum.\n\nParameters\n----------\na : Num\n    The first.\n",
                                 style: :numpy, preprocess_types: true,
                                 type_aliases: { "Num" => "numbers.Number" })
    assert_includes numpy.render(:pseudoxml), "numbers.Number"
  end
end

class LoadTest < Minitest::Test
  def test_missing_function
    native = Rstx.const_get(:Native)
    error = assert_raises(LoadError) { native.attach_functions(rstx_no_such_function: ["rstx_status", []]) }
    assert_match(/\Alibrstx \d+\.\d+\.\d+ has no function rstx_no_such_function: this package needs a newer/,
                 error.message)
  end

  def test_not_librstx
    libc = Dir["/{usr/,}lib{64,}/{,*-linux-gnu/}libc.so.6"].first
    skip "no C library to load" if libc.nil?
    lib = File.expand_path("../lib", __dir__)
    _, err, status = Open3.capture3({ "RSTX_LIBRARY" => libc }, RbConfig.ruby, "-I", lib, "-e", 'require "rstx"')
    refute status.success?
    assert_includes err, "is not librstx"
  end
end

# CI runs the tests with YJIT and ZJIT (RSTX_EXPECT_JIT names the one);
# this makes sure that it really ran with it.
class JitTest < Minitest::Test
  def test_expected_jit_is_on
    jit = ENV.fetch("RSTX_EXPECT_JIT", "")
    skip "RSTX_EXPECT_JIT is not set" if jit.empty?

    case jit
    when "yjit" then assert defined?(RubyVM::YJIT) && RubyVM::YJIT.enabled?, "YJIT is off"
    when "zjit" then assert defined?(RubyVM::ZJIT) && RubyVM::ZJIT.enabled?, "ZJIT is off"
    else flunk "unknown JIT #{jit}"
    end
  end
end
