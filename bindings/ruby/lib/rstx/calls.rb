# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require_relative "errors"
require_relative "native"

module Rstx
  # Calls into the library: strings in and out, status codes, buffers, and
  # the callbacks through which the library calls Ruby. Internal.
  module Calls
    module_function

    # The bytes of +text+ in memory of the library's own, and their number:
    # UTF-8 (or binary) strings as they are, others converted to UTF-8.
    # Objects that convert implicitly (+to_str+) are taken as core methods
    # take them; symbols only where +name+ is not "text" (names of
    # directives and roles, options, paths), as "a" + :b is a TypeError too.
    def bytes(text, name = "text")
      text = text.to_s if text.is_a?(Symbol) && name != "text"
      string = String.try_convert(text)
      raise TypeError, "#{name}: expected a String, got #{text.class}" if string.nil?

      text = string

      text = text.encode(Encoding::UTF_8) unless [Encoding::UTF_8, Encoding::BINARY].include?(text.encoding)
      [FFI::MemoryPointer.from_string(text), text.bytesize]
    end

    # Calls the block with the bytes of +text+ (see #bytes) and their number.
    def with_bytes(text, name = "text")
      pointer, size = bytes(text, name)
      yield pointer, size
    end

    # The +size+ bytes at +pointer+, which the library owns, copied into a
    # binary string.
    def binary(pointer, size)
      return String.new(encoding: Encoding::BINARY) if size.zero? || pointer.null?

      pointer.read_bytes(size)
    end

    # The UTF-8 string of +size+ bytes at +pointer+, which the library owns.
    def string(pointer, size)
      binary(pointer, size).force_encoding(Encoding::UTF_8)
    end

    # Calls the block with out-parameters for a string (a pointer and a
    # length) and returns the block's status and the string.
    def string_out
      pointer = FFI::MemoryPointer.new(:pointer)
      size = FFI::MemoryPointer.new(:size_t)
      status = yield pointer, size
      [status, status == ABI::OK ? string(pointer.read_pointer, size.read(:size_t)) : nil]
    end

    def last_error
      _, message = string_out { |pointer, size| Native.rstx_last_error(pointer, size) }
      message
    end

    # The names of the library's status codes (RSTX_ERROR_*).
    STATUSES = {
      ABI::ERROR_NULL_POINTER => :null_pointer,
      ABI::ERROR_INVALID_ARGUMENT => :invalid_argument,
      ABI::ERROR_INVALID_UTF8 => :invalid_utf8,
      ABI::ERROR_TOO_LARGE => :too_large,
      ABI::ERROR_NOT_FOUND => :not_found
    }.freeze

    def check(status)
      return if status == ABI::OK

      message = last_error
      name = STATUSES.fetch(status, :internal)
      raise InputError.new(message, status: name) if %i[invalid_utf8 too_large].include?(name)

      raise Error.new(message, status: name)
    end

    # Calls the block with an out-parameter for a handle and returns the
    # handle, once the block's status was checked.
    def handle_out
      out = FFI::MemoryPointer.new(:pointer)
      check(yield(out))
      out.read_pointer
    end

    # Calls the block with an out-parameter of +type+ and returns its value.
    def value_out(type)
      out = FFI::MemoryPointer.new(type)
      check(yield(out))
      out.read(type)
    end

    # The bytes of the buffer the block makes, as a binary string; the
    # buffer is freed.
    def take_buffer(&)
      buffer = handle_out(&)
      begin
        pointer = FFI::MemoryPointer.new(:pointer)
        size = FFI::MemoryPointer.new(:size_t)
        check(Native.rstx_buffer_data(buffer, pointer, size))
        binary(pointer.read_pointer, size.read(:size_t))
      ensure
        Native.rstx_buffer_free(buffer)
      end
    end

    FRAMES = :__rstx_callback_frames
    private_constant :FRAMES

    # Runs the block, a call into the library that may call Ruby back. An
    # exception a callback could not hand to the library as a result (one
    # that is not a StandardError, such as Interrupt or SystemExit, or one
    # meant to be raised again) is raised once the library returns.
    #
    # Frames are fiber-local, as callbacks run on the fiber that called the
    # library.
    def around
      frames = (Thread.current[FRAMES] ||= [])
      frame = []
      frames.push(frame)
      begin
        result = yield
      ensure
        frames.pop
      end
      raise frame.first unless frame.empty?

      result
    end

    # Whether an exception is waiting to be raised once the library returns:
    # callbacks then fail at once, without running Ruby code of the user.
    def pending?
      frame = Thread.current[FRAMES]&.last
      frame.nil? || !frame.empty?
    end

    # Keeps +exception+ to be raised once the library returns (the first
    # one wins).
    def defer(exception)
      frame = Thread.current[FRAMES]&.last
      frame << exception if frame && frame.empty?
    end

    # Calls +callable+ with +args+ in a fiber of its own and returns
    # [true, its result] or [false, the exception it raised].
    #
    # No jump may cross the library's frames: the fiber turns a +return+ or
    # +break+ of a block into a LocalJumpError and a +throw+ into an
    # UncaughtThrowError, which are raised in the fiber, as they cannot leave
    # it.
    def guarded(callable, *args)
      fiber = Fiber.new(blocking: true) { callable.call(*args) }
      [true, fiber.resume]
    rescue Exception => e # rubocop:disable Lint/RescueException
      [false, e]
    end

    # The result of a callback: +block+'s, or +failure+ if it raises, which
    # must not happen, as no exception may cross the library's frames.
    def callback(failure)
      return failure if pending?

      yield
    rescue Exception => e # rubocop:disable Lint/RescueException
      defer(e)
      failure
    end
  end
end
