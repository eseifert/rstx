Plain::

   literal

.. code-block:: python

   print(1)

.. code-block::

   no language

.. highlight:: c
   :linenothreshold: 3

Short::

   int x;

Long::

   int a;
   int b;
   int c;

.. code-block::
   :linenos:
   :emphasize-lines: 1,3-4
   :caption: The *caption*
   :name: the-code
   :class: extra
   :lineno-start: 7
   :dedent: 2
   :force:

     a
     b
     c
     d

.. sourcecode:: rst
   :emphasize-lines: 2-

   one
   two
   three

.. code-block:: python
   :caption: Plain caption

   x

.. code-block:: text
   :dedent:

       indented
         more

.. code-block:: none
   :emphasize-lines: 0, 9

   out of range

.. code-block::
   :emphasize-lines: 1-x

   invalid

.. highlight:: python
   :force:

.. parsed-literal::

   *parsed*

.. table:: A table

   = =
   a b
   = =

.. figure:: picture.png

   A caption.
