.. _before:

.. only:: mytag

   Kept.

   * And a list.

.. only:: other

   Removed.

.. only:: not other and (mytag or other)

   Kept too.

.. only:: other if mytag else mytag

   Removed again.

.. only:: mytag

.. only:: mytag-x

   Malformed: kept.

After.
