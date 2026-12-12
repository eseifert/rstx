# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require "ffi"
require_relative "abi"

module Rstx
  # The library, loaded with the ffi gem: RSTX_LIBRARY, the copy in a
  # platform gem, or the system's librstx; refused if its ABI revision is not
  # the one this package was written for. Every function of ABI::FUNCTIONS
  # becomes a module function.
  #
  # Strings are passed to the library in memory of its own (FFI::MemoryPointer),
  # never as pointers into Ruby strings, which the garbage collector may move
  # while the library runs Ruby code in a callback or runs without the GVL.
  module Native
    extend FFI::Library
    include ABI

    class << self
      # The path of the library to load: RSTX_LIBRARY, the copy in a
      # platform gem (listed first in native/index), or "rstx" for the
      # system's search.
      def library_path
        path = ENV.fetch("RSTX_LIBRARY", "")
        return path unless path.empty?

        index = File.join(__dir__, "native", "index")
        if File.file?(index)
          first = File.readlines(index, chomp: true).find { |line| !line.empty? }
          return File.join(__dir__, "native", first) if first
        end
        "rstx"
      end

      def load_library
        path = library_path
        begin
          ffi_lib(path)
        rescue LoadError => e
          raise LoadError, "librstx not found (#{e.message.lines.first&.chomp}): set RSTX_LIBRARY, " \
                           "install a platform gem with the library, or install librstx"
        end
        begin
          attach_function(:rstx_abi_version, [], :uint32)
        rescue FFI::NotFoundError
          raise LoadError, "#{path} is not librstx"
        end
        # The ABI revision changes with every incompatible change.
        abi = rstx_abi_version
        raise LoadError, "librstx has ABI #{abi}, this package needs #{ABI::ABI_VERSION}" if abi != ABI::ABI_VERSION

        attach_functions(ABI::FUNCTIONS)
      end

      # Attaches `functions`; within an ABI revision, releases only add
      # functions, so an older library may lack some.
      def attach_functions(functions)
        functions.each do |name, (restype, params)|
          next if respond_to?(name)

          attach_function(name, params.map { |t| ABI::TYPES.fetch(t) }, ABI::TYPES.fetch(restype),
                          blocking: ABI::BLOCKING.include?(name))
        rescue FFI::NotFoundError
          v = rstx_version
          raise LoadError, "librstx #{v >> 16}.#{(v >> 8) & 0xFF}.#{v & 0xFF} has no function #{name}: " \
                           "this package needs a newer librstx"
        end
      end
    end

    callback :rstx_file_reader, %i[pointer pointer size_t pointer size_t pointer], :int32
    callback :rstx_xref_resolver,
             %i[pointer pointer size_t pointer size_t pointer size_t pointer size_t pointer], :int32
    callback :rstx_extension_fn, %i[pointer pointer], :int32

    load_library
  end
end
