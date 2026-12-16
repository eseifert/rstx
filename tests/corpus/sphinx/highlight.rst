Plain Python, written as Sphinx guesses it::

   import os
   print(os.sep)  # "<sep>" & more

Not Python, so not highlighted::

   $ ls -l

.. code-block:: python

   import os
   x = "<a>"

.. code:: rust

   fn main() {
       let s = "multi
   line";
   }

.. sourcecode:: c
   :linenos:
   :emphasize-lines: 2-3

   /* a comment
      over lines */
   int x = 1;

.. code-block:: python
   :lineno-start: 9
   :emphasize-lines: 1,3
   :caption: A docstring over lines

   def f():
       """Doc
       string."""
       return 1

.. code-block:: pycon

   >>> 1 + 1
   2

.. code-block:: none

   import os

.. code-block:: nolang

   one <two>

.. code-block:: python

   x = $y

.. code-block:: python
   :force:

   x = $y

.. highlight:: bash

::

   echo "$HOME"

.. highlight:: default

::

   >>> print(1)
   1

.. code-block:: guess

   #!/usr/bin/env python
   import os

.. code-block:: guess

   # vim: ft=ruby
   puts 1

.. code-block:: guess

   #include <stdio.h>
   int main(void) { return 0; }

.. code-block:: guess

   <?php echo 1; ?>

.. code-block:: guess

   $ ls -l

.. code-block:: guess

   plain <text>

.. role:: py(code)
   :language: python

.. role:: plain(code)

.. role:: weird(code)
   :language: nolang
   :class: extra

Inline: :py:`import os`, :code:`x < 1`, :plain:`y`, :weird:`z & w`, :py:`a = $b`.
