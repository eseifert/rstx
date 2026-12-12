# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

module Rstx
  # A failed call into the library.
  class Error < StandardError
    # The rstx_status of the call (nil for errors of the package itself).
    attr_reader :status

    def initialize(message = nil, status: nil)
      super(message)
      @status = status
    end
  end

  # Input the parser refuses: not UTF-8 (unless lossy_utf8) or larger than
  # max_input_bytes.
  class InputError < Error; end

  # A document used after Document#close, or an extension context used after
  # its call.
  class ClosedError < Error; end

  # Raise from a file reader to refuse a file.
  class FileNotAllowed < StandardError; end

  # Raised by a directive or role: a system message of +level+ (an error by
  # default) replaces the directive or role.
  class ExtensionError < StandardError
    attr_reader :level

    def initialize(message, level: Level::ERROR)
      super(message)
      @level = level
    end
  end

  # The levels of diagnostics, docutils' levels of system messages.
  module Level
    DEBUG = 0
    INFO = 1
    WARNING = 2
    ERROR = 3
    SEVERE = 4

    NAMES = %i[debug info warning error severe].freeze
  end
end
