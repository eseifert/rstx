.. py:function:: plain()

.. py:module:: mod

.. py:function:: spam(eggs, ham=1, *args, key: int = 2, **kw) -> list[int]
   :async:

   Spam.

.. py:function:: pos(a, b, /, c, *, d=None, e: str | None = "x")

.. py:function:: weird(a, [b, c[, d]])

.. py:function:: odd(a=1 if x else 2)

.. py:class:: Thing(x: Optional[int] = None)
   :final:

   A thing.

   .. py:method:: run(self) -> None

   .. py:method:: build(cls, *items: str) -> Thing
      :classmethod:

   .. py:staticmethod:: helper(value=[1,2])

   .. py:attribute:: size
      :type: int
      :value: 0

   .. py:property:: area
      :type: float

   .. py:method:: Thing.again()

.. py:exception:: Failure

.. py:data:: CONSTANT
   :annotation: = 42

.. py:decorator:: wrap(func)

.. py:currentmodule:: None

.. py:function:: other.qualified(x: Literal["a", 'b'], y: ~typing.Any)

.. py:function:: generic[T, U](x: T) -> U

.. py:data:: plain_data

.. py:function:: plain()

See :py:func:`mod.spam`, :py:class:`mod.Thing`, :py:meth:`mod.Thing.run`,
:py:attr:`mod.Thing.size` and :py:mod:`mod`.
