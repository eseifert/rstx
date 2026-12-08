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
// [FileReader] and [FileRoot]), the raw directive is disabled, resources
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

// Version returns the version of the C library, such as "0.2.0".
func Version() string {
	v := uint32(C.rstx_version())
	return fmt.Sprintf("%d.%d.%d", v>>16, v>>8&0xff, v&0xff)
}

// The errors that an [*Error] wraps, for [errors.Is].
var (
	// ErrInvalidArgument: an argument, such as the value of an option,
	// is out of range.
	ErrInvalidArgument = errors.New("rstx: invalid argument")
	// ErrInvalidUTF8: the input is not valid UTF-8 (see [LossyUTF8]).
	ErrInvalidUTF8 = errors.New("rstx: invalid UTF-8")
	// ErrTooLarge: the input is larger than the limit of [MaxInputBytes].
	ErrTooLarge = errors.New("rstx: input too large")
	// ErrNotFound: what was asked for does not exist.
	ErrNotFound = errors.New("rstx: not found")
	// ErrInternal: a bug in rstx.
	ErrInternal = errors.New("rstx: internal error")
	// ErrClosed: the document was closed.
	ErrClosed = errors.New("rstx: document closed")
)

// An Error is a failure the C library reports: its status code and
// message. It wraps one of the Err* values, depending on the code.
type Error struct {
	// Code is the library's status, one of the RSTX_ERROR_* values of
	// rstx.h.
	Code int
	// Message is the library's description of the problem.
	Message string
}

func (e *Error) Error() string {
	if e.Message == "" {
		return fmt.Sprintf("rstx: error %d", e.Code)
	}
	return "rstx: " + e.Message
}

// Unwrap returns the Err* value of the error's code.
func (e *Error) Unwrap() error {
	switch e.Code {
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
	return &Error{Code: int(status), Message: goString(ptr, n)}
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
