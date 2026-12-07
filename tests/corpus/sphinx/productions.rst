.. productionlist::
   try_stmt: `try1_stmt` | `try2_stmt`
   try1_stmt: "try" ":" `suite`
            : ("except" [`expression` ["as" `target`]] ":" `suite`)+
   suite: `stmt_list` NEWLINE

.. productionlist:: grammar
   expr: `term` ("+" `term`)* | `other:value`
   term: `~grammar:expr` | `:suite` \
         | `undefined`

See :token:`suite`, :token:`grammar:term` and :token:`~grammar:expr`.

.. productionlist::
   suite: "again"
   ünï-côde: `ünï-côde`
