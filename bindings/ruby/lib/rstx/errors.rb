# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

module Rstx
  # The base of the gem's errors: a failed call into the library, and the
  # errors below.
  class Error < StandardError
    # Why the library refused the call, as a Symbol: +:null_pointer+,
    # +:invalid_argument+, +:invalid_utf8+, +:too_large+, +:not_found+ or
    # +:internal+ (a bug in rstx); nil for errors of the gem itself.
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

  # Raise from a file reader to refuse a file that the host does not let
  # documents read, such as one outside the directory it serves
  # (Errno::EACCES is the operating system's refusal).
  class FileNotAllowedError < Error; end

  # Raised by a directive or role: a system message of +level+ (an error by
  # default) replaces the directive or role.
  class ExtensionError < Error
    # The level of the system message, a Level number.
    attr_reader :level

    # +level+ is a Level number or its name (+:warning+, as
    # Diagnostic#severity gives it); others raise an ArgumentError.
    def initialize(message, level: Level::ERROR)
      super(message)
      @level = Level.number(level)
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

    # The number of +level+: a number from DEBUG to SEVERE, or its name.
    def self.number(level)
      return level if level.is_a?(Integer) && level.between?(DEBUG, SEVERE)
      return NAMES.index(level) if NAMES.include?(level)

      raise ArgumentError, "no level #{level.inspect}"
    end
  end
end
