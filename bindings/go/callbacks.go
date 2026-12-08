// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <stdint.h>
*/
import "C"

import (
	"runtime/cgo"
	"sync"
	"unsafe"
)

// The Go values the library's callbacks use during one call, such as a
// parse. The library gets a cgo.Handle of a *callback as user data; the
// handles are deleted when the call is done.
//
// A panic must not unwind into the library, so a callback recovers it,
// keeps it here and reports a failure to the library; once the library
// returns, raise panics again with the value, on the goroutine that
// called it.
type callbacks struct {
	handles []cgo.Handle

	mu     sync.Mutex
	caught bool
	value  any
}

type callback struct {
	value any
	owner *callbacks
}

// add returns the user data for a callback that uses value.
func (c *callbacks) add(value any) C.uintptr_t {
	h := cgo.NewHandle(&callback{value: value, owner: c})
	c.handles = append(c.handles, h)
	return C.uintptr_t(h)
}

func (c *callbacks) release() {
	for _, h := range c.handles {
		h.Delete()
	}
	c.handles = nil
}

// keep keeps the first panic of a callback.
func (c *callbacks) keep(value any) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.caught {
		c.caught, c.value = true, value
	}
}

// raise panics with the value a callback panicked with, if any.
func (c *callbacks) raise() {
	c.mu.Lock()
	caught, value := c.caught, c.value
	c.mu.Unlock()
	if caught {
		panic(value)
	}
}

// callbackOf returns the callback of a callback's user data.
func callbackOf(userData unsafe.Pointer) *callback {
	cb, _ := cgo.Handle(uintptr(userData)).Value().(*callback)
	return cb
}
