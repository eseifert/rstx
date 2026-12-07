.. py:class:: Thing

.. py:function:: send(message, recipient, priority=1, *extra)

   Send a message.

   :param str message: The message.
   :param recipient: Who gets it.
   :type recipient: ~mod.Thing or None
   :param priority: How urgent, *low* first.
   :type priority: int, optional
   :param extra: More.
   :keyword timeout: Seconds.
   :type timeout: list[float] | None
   :raises ValueError: if the message is empty.
   :raises TypeError: if it is not text.
   :returns: The id of the message.
   :rtype: int
   :var count: Messages sent.
   :vartype count: int
   :meta private:
   :other: An unknown field.
   :param: no name

   More text.

   :returns: Second list.

.. py:function:: one(x)

   :param x: Only one.
   :raises Thing: Always.
   :rtype: Thing
