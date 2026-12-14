// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// Package rstx parses reStructuredText and converts it to HTML, Markdown,
// plain text, JSON and pseudo-XML. It is the Go binding of rstx, whose Rust
// core builds the same document tree as docutils and writes HTML as
// docutils' HTML5 writer does; it also reads a single-document subset of
// Sphinx.
//
// The package calls the C library librstx through cgo and finds it with
// pkg-config (the package rstx), so the library must be installed, for
// example with cargo-c from rstx's sources.
//
// The defaults are safe for untrusted input: no files are read (see
// [Files] and [FileRoot]), the raw directive is disabled, resources
// are limited, and HTML only links to harmless URLs.
//
// A [Document] holds the parsed document in the C library; [Document.Root]
// copies its tree into Go values once, and [Document.Close] frees the
// library's copy (the garbage collector frees it too, later).
package rstx

/*
#cgo pkg-config: rstx
#include <stdlib.h>
#include <rstx.h>
*/
import "C"

import (
	"errors"
	"fmt"
	"runtime"
	"unsafe"
)

// Version returns the version of the C library, such as "0.3.0".
func Version() string {
	v := uint32(C.rstx_version())
	return fmt.Sprintf("%d.%d.%d", v>>16, v>>8&0xff, v&0xff)
}

// The errors that an [*Error] wraps, for [errors.Is].
var (
	// ErrInvalidArgument is returned when an argument, such as the value
	// of an option, is out of range.
	ErrInvalidArgument = errors.New("rstx: invalid argument")
	// ErrInvalidUTF8 is returned when the input is not valid UTF-8 (see
	// [LossyUTF8]).
	ErrInvalidUTF8 = errors.New("rstx: invalid UTF-8")
	// ErrTooLarge is returned when the input is larger than the limit of
	// [MaxInputBytes], or when an extension builds more than the node
	// limit ([MaxNodes]) allows.
	ErrTooLarge = errors.New("rstx: input too large")
	// ErrNotFound is returned when what was asked for does not exist.
	ErrNotFound = errors.New("rstx: not found")
	// ErrInternal is returned for a bug in rstx.
	ErrInternal = errors.New("rstx: internal error")
)

// ErrClosed is returned when a closed [Document] is used. It is returned
// as it is, not wrapped in an [*Error].
var ErrClosed = errors.New("rstx: document closed")

// An Error is a failure the C library reports, as [os.PathError] is one of
// the operating system: what kind of failure it is, and the library's
// description of it.
type Error struct {
	// Err is the kind of failure: ErrInvalidArgument, ErrInvalidUTF8,
	// ErrTooLarge, ErrNotFound or ErrInternal.
	Err error
	// Message is the library's description of the problem.
	Message string
}

// Error returns the library's message, or that of Err if there is none.
func (e *Error) Error() string {
	if e.Message == "" {
		return e.Err.Error()
	}
	return "rstx: " + e.Message
}

// Unwrap returns Err.
func (e *Error) Unwrap() error { return e.Err }

// statusError returns the sentinel error of a status of the library.
func statusError(status C.rstx_status) error {
	switch status {
	case C.RSTX_ERROR_INVALID_ARGUMENT:
		return ErrInvalidArgument
	case C.RSTX_ERROR_INVALID_UTF8:
		return ErrInvalidUTF8
	case C.RSTX_ERROR_TOO_LARGE:
		return ErrTooLarge
	case C.RSTX_ERROR_NOT_FOUND:
		return ErrNotFound
	default:
		return ErrInternal
	}
}

// call runs a function of the C library and turns a status other than
// RSTX_OK into an *Error with the library's message. The message is kept
// per thread, so the goroutine stays on its thread meanwhile.
func call(f func() C.rstx_status) error {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	status := f()
	if status == C.RSTX_OK {
		return nil
	}
	var ptr *C.char
	var n C.size_t
	C.rstx_last_error(&ptr, &n)
	return &Error{Err: statusError(status), Message: goString(ptr, n)}
}

// goString copies n bytes at ptr into a Go string.
func goString(ptr *C.char, n C.size_t) string {
	if n == 0 {
		return ""
	}
	return string(unsafe.Slice((*byte)(unsafe.Pointer(ptr)), n))
}

// cString returns a pointer to the bytes of s for a call into the
// library, which only reads them during the call.
func cString(s string) (*C.char, C.size_t) {
	return (*C.char)(unsafe.Pointer(unsafe.StringData(s))), C.size_t(len(s))
}

// cBytes is cString for a byte slice.
func cBytes(b []byte) (*C.char, C.size_t) {
	return (*C.char)(unsafe.Pointer(unsafe.SliceData(b))), C.size_t(len(b))
}
