#!/usr/bin/env python3
"""A module docstring
over two lines."""

from __future__ import annotations
import os.path as osp, sys
from . import sibling
lazy import json
lazy from collections import abc


@dataclass(frozen=True)
class Point(Base, metaclass=Meta):
    '''The class docstring.'''
    x: int = 0x_ff + 0o17 + 0b1010 + 1_000 + 3.14 + .5e-3 + 1e10j + 7.

    def __init__(self, *args, **kwargs) -> None:
        super().__init__()
        self.name = f"{self.x!r:>10} and {{braces}} {args[0]=}"
        self.raw = rb'\d+\'' + Rf"{x}\n" + b"\x41\101\n" + u"\N{BULLET} •"
        self.old = "%(name)s is %-5.2f%%" % {"name": 1} + "{0.real[1]!s:^{w}}"

    async def run(self):
        async for item in aiter(self):
            yield from item
        await other.print(len(self), __name__, NotImplemented)
        return lambda y: y if y is not None and y not in () else False

    @property
    def area(self): return self.x ** 2 @ matrix  # a comment


match command.split():
    case [action, _]:
        pass
    case Point(x=0) | _:
        raise ValueError("bad") from None
    case _:
        result = (x := 10) != 9 << 2 >> 1
match = case = 1
print(match, case, ñame, $error ?, \
      `backtick`)
