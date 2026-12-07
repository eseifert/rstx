# -*- coding: utf-8 -*-
"""Shapes, measured in m²."""

import dataclasses


class Shape:
    """A shape."""

    class Kind:
        name = "shape"

    def area(self) -> float:
        raise NotImplementedError


@dataclasses.dataclass(
    frozen=True,
)
class Square(Shape):
    side: float = 1.0

    @property
    def area(self) -> float:
        def helper(x):
            return x * x

        return helper(self.side)

    # Squares have no other methods.


def describe(shape: Shape,
             unit: str = "m²") -> str:
    return f"{shape.area:{'.2f'}} {unit}"  # formatted
