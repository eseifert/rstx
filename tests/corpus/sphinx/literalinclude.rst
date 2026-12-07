.. highlight:: none

.. literalinclude:: files/example.py

.. literalinclude:: files/example.py
   :language: none
   :start-after: import os
   :end-before: def main
   :lineno-match:
   :tab-width: 4
   :emphasize-lines: 2,4
   :caption:
   :name: greeter

.. literalinclude:: files/example.py
   :lines: 8-9, 12-
   :dedent: 4
   :prepend: # start
   :append: # end
   :class: tight

.. literalinclude:: files/example.py
   :start-at: def greet
   :end-at: return
   :dedent:
   :linenos:
   :lineno-start: 10
   :caption: The *greet* method

.. literalinclude:: files/latin1.txt
   :encoding: latin-1

.. literalinclude:: files/latin1.txt

.. literalinclude:: files/missing.py

.. literalinclude:: files/example.py
   :start-at: nowhere

.. literalinclude:: files/example.py
   :end-before: # A module.

.. literalinclude:: files/example.py
   :lines: 20-30

.. literalinclude:: files/example.py
   :lines: 1,3
   :lineno-match:

.. literalinclude:: files/example.py
   :start-at: x
   :start-after: y

.. literalinclude:: files/shapes.py
   :pyobject: Square.area

.. literalinclude:: files/shapes.py
   :pyobject: Square
   :lineno-match:
   :end-before: def area

.. literalinclude:: files/shapes.py
   :pyobject: describe
   :emphasize-lines: 3

.. literalinclude:: files/shapes.py
   :pyobject: Shape.Kind
   :dedent:

.. literalinclude:: files/shapes.py
   :pyobject: helper

.. literalinclude:: files/example.py
   :pyobject: Greeter

.. literalinclude:: files/shapes.py
   :pyobject: Square
   :diff: files/example.py

See :numref:`greeter`.
