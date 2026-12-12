# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require_relative "lib/rstx/version"

# The gem without a platform loads the library RSTX_LIBRARY names or the
# system's librstx. With RSTX_GEM_PLATFORM set (such as x86_64-linux-gnu; rake
# platform_gem[PLATFORM] sets it), the gem is for that platform and bundles the
# files of lib/rstx/native, which lists them in its index, the library first.
Gem::Specification.new do |spec|
  spec.name = "rstx"
  spec.version = Rstx::VERSION
  spec.authors = ["Erich Seifert"]
  spec.email = ["dev@erichseifert.de"]
  spec.summary = "Fast, safe reStructuredText parsing and conversion"
  spec.description = "Ruby bindings of rstx, whose Rust core parses reStructuredText into the same document " \
                     "tree as docutils and writes HTML, Markdown, LaTeX, Typst, DocBook, OpenDocument text, " \
                     "manual pages, plain text, JSON and docutils' XML. It also reads a single-document subset " \
                     "of Sphinx and Python docstrings."
  spec.homepage = "https://github.com/eseifert/rstx"
  # (MIT OR Apache-2.0) AND BSD-2-Clause AND PSF-2.0 AND Unicode-3.0: the
  # library's code under other licenses is listed in COPYRIGHT.md.
  spec.licenses = ["MIT", "Apache-2.0", "BSD-2-Clause", "PSF-2.0", "Unicode-3.0"]
  spec.required_ruby_version = ">= 3.3"
  spec.metadata = {
    "homepage_uri" => spec.homepage,
    "source_code_uri" => "#{spec.homepage}/tree/main/bindings/ruby",
    "changelog_uri" => "#{spec.homepage}/blob/main/CHANGELOG.md",
    "bug_tracker_uri" => "#{spec.homepage}/issues"
  }

  platform = ENV.fetch("RSTX_GEM_PLATFORM", "")
  natives = []
  unless platform.empty?
    spec.platform = Gem::Platform.new(platform)
    index = File.join(__dir__, "lib/rstx/native/index")
    raise "#{index} is missing: put the library for #{platform} into lib/rstx/native" unless File.file?(index)

    natives = ["lib/rstx/native/index"] +
              File.readlines(index, chomp: true).reject(&:empty?).map { |file| "lib/rstx/native/#{file}" }
  end
  # The license texts are copied next to the gemspec when the gem is built
  # (rake build), as a gem cannot hold files outside its directory.
  licenses = %w[LICENSE-MIT LICENSE-APACHE COPYRIGHT.md].select { |file| File.file?(File.join(__dir__, file)) } +
             Dir.glob("LICENSES/*", base: __dir__)
  spec.files = Dir.glob("lib/**/*.rb", base: __dir__) + %w[README.md rstx.gemspec] + licenses + natives

  spec.add_dependency "ffi", "~> 1.17"
end
