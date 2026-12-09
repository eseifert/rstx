Code in each language that rubricator has a lexer for, highlighted as
docutils highlights it with Pygments.

.. code:: c

   #include <stdio.h>
   /* A comment. */
   int main(void) { printf("%d\n", 0x2A); return 0; }

.. code:: cpp

   template <typename T> constexpr T twice(T x) noexcept { return x * 2; }
   std::vector<int> v{1, 2, 3}; // a comment

.. code:: csharp

   public sealed class Point { public int X { get; init; } = 1; }
   var s = $"{p.X}";

.. code:: css

   a:hover, .note > p { color: #f00 !important; margin: 0 1.5em; }

.. code:: docker

   FROM debian:stable
   RUN apt-get update && apt-get install -y curl
   ENV LANG=C.UTF-8

.. code:: go

   func main() {
       ch := make(chan int, 1)
       fmt.Println(`raw`, 'x', 1e3)
   }

.. code:: groovy

   def greet(String name) { println "Hello, ${name}!" }

.. code:: html

   <!DOCTYPE html>
   <p class="x">Text &amp; <b>bold</b><!-- a comment --></p>
   <script>let x = 1;</script>
   <style>p { color: red; }</style>

.. code:: java

   @Override
   public String toString() { return "x" + 1L; }

.. code:: javascript

   const re = /a+b/g; let s = `t ${1 + 2}`; async function f() { await g(); }

.. code:: jsx

   const App = () => <div className="x">{items.map(i => <Item key={i} />)}</div>;

.. code:: json

   {"a": [1, 2.5, true, null], "b": {"c": "d"}}

.. code:: kotlin

   data class User(val name: String, var age: Int = 0)
   fun main() = println("${User("a").name}")

.. code:: lua

   local t = { x = 1, [2] = "two" } -- a comment
   for k, v in pairs(t) do print(k, v) end

.. code:: make

   CFLAGS ?= -O2
   all: main.o
   	$(CC) $(CFLAGS) -o $@ $^

.. code:: markdown

   # Title

   Some *emphasis*, `code` and a [link](https://example.org).

   - item

.. code:: php

   <?php
   $x = ['a' => 1];
   echo "Value: {$x['a']}\n";
   ?>

.. code:: python

   @decorator
   async def f(x: int = 1, *args, **kwargs) -> str:
       return f"{x!r:>10}"  # a comment

.. code:: pycon

   >>> 1 + 1
   2
   >>> print("a")
   a

.. code:: pytb

   Traceback (most recent call last):
     File "<stdin>", line 1, in <module>
   ZeroDivisionError: division by zero

.. code:: rst

   Title
   =====

   Some *emphasis* and a `link <https://example.org>`_.

   .. note:: A note.

.. code:: ruby

   class Foo < Bar
     def initialize(x) = @x = x
   end
   puts :symbol, "#{1 + 1}"

.. code:: rust

   #[derive(Debug)]
   pub struct S<'a> { name: &'a str }
   fn main() { println!("{}", 1_000u32); }

.. code:: bash

   for f in *.rst; do echo "${f%.rst}" | wc -c; done
   export X=$(pwd)

.. code:: console

   $ echo hello
   hello
   # whoami
   root

.. code:: sql

   SELECT name, COUNT(*) FROM users WHERE id > 10 GROUP BY name; -- a comment

.. code:: swift

   struct Point { var x: Double }
   let p = Point(x: 1.5); print("\(p.x)")

.. code:: latex

   \documentclass{article}
   \begin{document}
   Some $x^2$ math. % a comment
   \end{document}

.. code:: typescript

   interface Shape { area(): number }
   const f = <T,>(x: T): T => x;

.. code:: xml

   <?xml version="1.0"?>
   <root attr="1"><![CDATA[data]]><child/></root>

.. code:: yaml

   key: value
   list:
     - 1
     - "two"
   anchor: &a {x: 1}

.. code:: zig

   const std = @import("std");
   pub fn main() !void { std.debug.print("{d}\n", .{42}); }

.. code:: ini

   [section]
   key = value ; a comment

.. code:: toml

   [package]
   name = "x"
   version = "0.1.0"
   date = 2026-12-09

.. code:: cmake

   cmake_minimum_required(VERSION 3.20)
   add_executable(app main.c) # a comment

.. code:: diff

   --- a/file
   +++ b/file
   @@ -1 +1 @@
   -old
   +new

.. code:: pot

   #: src/main.c:10
   msgid "Hello"
   msgstr ""

.. code:: django

   {% for item in items %}{{ item.name|upper }}{% endfor %}

.. code:: html+django

   <ul>{% for i in items %}<li>{{ i }}</li>{% endfor %}</ul>

.. code:: css+django

   p { color: {{ color }}; }

.. code:: javascript+django

   var items = {{ items|safe }};

.. code:: xml+django

   <items>{% for i in items %}<item>{{ i }}</item>{% endfor %}</items>

.. code:: yaml+jinja

   name: {{ name }}
   {% if x %}enabled: true{% endif %}

.. code:: sql+jinja

   SELECT * FROM {{ table }} WHERE id = {{ id }}

.. code:: handlebars

   {{#each items}}<li>{{this}}</li>{{/each}}

.. code:: html+handlebars

   <ul>{{#each items}}<li>{{name}}</li>{{/each}}</ul>

.. code:: starlark

   cc_library(name = "lib", srcs = glob(["*.c"]))

Inline code in a language: :code:`plain`, and with a role:

.. role:: py(code)
   :language: python

:py:`print(len([1, 2]))`
