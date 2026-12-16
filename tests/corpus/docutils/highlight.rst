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

.. code:: abap

   REPORT zhello.
   DATA lv_count TYPE i VALUE 42.
   WRITE: / 'Hello', lv_count. " a comment

.. code:: abnf

   rulelist = 1*( rule / (*c-wsp c-nl) )
   DIGIT    = %x30-39 ; a comment

.. code:: actionscript

   var count:Number = 42; // a comment
   function greet(name:String):void { trace("Hello, " + name); }

.. code:: actionscript3

   package { public class Main extends Sprite { private var n:int = 0x2A; } }

.. code:: ada

   procedure Hello is
   begin
      Put_Line ("Hello"); -- a comment
   end Hello;

.. code:: adl

   archetype (adl_version=2.0.5; rm_release=1.0.2)
       openEHR-EHR-OBSERVATION.example.v1.0.0

   language
       original_language = <[ISO_639-1::en]>

   definition
       OBSERVATION[id1] matches {    -- a comment
           data matches {*}
       }

.. code:: agda

   data Nat : Set where
     zero : Nat
     suc  : Nat -> Nat -- a comment

.. code:: aheui

   밯망희

.. code:: alloy

   sig Person { friends: set Person } -- a comment
   fact { no p: Person | p in p.friends }
   run {} for 3

.. code:: ambienttalk

   def greet(name) { system.println("Hello " + name) } // a comment
   def x := 42;

.. code:: amdgpu

   s_load_dwordx2 s[0:1], s[4:5], 0x0 ; a comment
   v_add_f32 v0, v1, v2
   s_endpgm

.. code:: ampl

   param n := 3; # a comment
   var x{1..n} >= 0;
   maximize obj: sum{i in 1..n} x[i];

.. code:: ng2

   <li *ngFor="let item of items" [class.active]="item.on" (click)="pick(item)">{{ item.name }}</li>

.. code:: ansys

   /PREP7 ! a comment
   K,1,0,0,0
   *DO,I,1,10
   *ENDDO

.. code:: antlr

   grammar Expr;
   expr : expr ('*'|'/') expr | INT ;
   INT  : [0-9]+ ; // a comment

.. code:: antlr-actionscript

   grammar T;
   options { language = ActionScript; }
   r : ID { trace($ID.text); } ;
   ID : 'a'..'z'+ ;

.. code:: antlr-csharp

   grammar T;
   options { language = CSharp; }
   start : ID { Console.WriteLine($ID.text); } ;

.. code:: antlr-cpp

   grammar T;
   options { language = Cpp; }
   start : ID { std::cout << $ID.text; } ;

.. code:: antlr-java

   grammar T;
   options { language = Java; }
   start : ID { System.out.println($ID.text); } ;

.. code:: antlr-perl

   grammar T;
   options { language = Perl5; }
   r : ID { print $ID.text; } ;
   ID : 'a'..'z'+ ;

.. code:: antlr-python

   grammar T;
   options { language = Python3; }
   start : ID { print($ID.text) } ;

.. code:: antlr-ruby

   grammar T;
   options { language = Ruby; }
   r : ID { puts $ID.text } ;
   ID : 'a'..'z'+ ;

.. code:: apacheconf

   <VirtualHost *:80>
       ServerName example.org
       DocumentRoot "/var/www/html" # a comment
   </VirtualHost>

.. code:: apl

   ⍝ a comment
   avg ← {(+/⍵)÷≢⍵}
   avg 1 2 3 4

.. code:: applescript

   tell application "Finder"
       set n to count of windows -- a comment
   end tell

.. code:: arrow

   function
   /--> int twice(int x)
   |  int y = x * 2
   |  print y, "a"
   \--< y
   main

.. code:: asc

   -----BEGIN PGP SIGNATURE-----

   iQEzBAEBCAAdFiEE0123456789abcdef
   =AbCd
   -----END PGP SIGNATURE-----

.. code:: asn1

   Message ::= SEQUENCE {
       id      INTEGER (0..255),
       name    UTF8String OPTIONAL -- a comment
   }

.. code:: augeas

   module Example =
     (* a comment *)
     let eol = Util.eol
     let entry = [ key /[a-z]+/ . del "=" "=" . store /[^\n]*/ . eol ]

.. code:: autohotkey

   ^j::
   MsgBox, Hello ; a comment
   return

.. code:: autoit

   Local $iCount = 42 ; a comment
   MsgBox(0, "Title", "Hello " & $iCount)

.. code:: awk

   BEGIN { FS = ":" }
   $3 > 1000 { print $1, NR } # a comment

.. code:: bare

   type Person {
     name: string # a comment
     age: optional<u8>
   }
   enum Color { RED = 1 GREEN }

.. code:: batch

   @echo off
   set COUNT=42
   if "%1"=="" (echo Hello %COUNT%) else goto :end
   rem a comment

.. code:: bbcbasic

   10 PRINT "Hello" : REM a comment
   20 A% = 42
   30 GOTO 10

.. code:: bbcode

   [b]Bold[/b] and [url=https://example.org]a link[/url]

.. code:: bc

   define f(x) { return (x * 2); } /* a comment */
   scale = 4
   f(3.5)

.. code:: bdd

   Feature: Greeting
     Scenario: Say hello # a comment
       Given a user named "Ann"
       When she logs in
       Then she sees "Hello"

.. code:: befunge

   >25*"!olleH",,,,,,@

.. code:: berry

   def greet(name) # a comment
       print("Hello " + name)
   end
   var x = 0x2A

.. code:: bitbake

   SUMMARY = "An example"
   SRC_URI = "git://example.org/repo.git;branch=main"
   do_install() {
       install -d ${D}${bindir}
   }

.. code:: blitzbasic

   ; a comment
   Global count% = 42
   Print "Hello"
   Function Twice(x) : Return x * 2 : End Function

.. code:: blitzmax

   ' a comment
   Local count:Int = 42
   Print "Hello"
   Function Twice:Int(x:Int) Return x * 2 End Function

.. code:: blueprint

   using Gtk 4.0;
   Label greeting { // a comment
     label: _("Hello");
   }

.. code:: bnf

   <expr> ::= <term> | <expr> "+" <term>

.. code:: boa

   p: Project = input; # a comment
   counts: output sum of int;
   visit(p, visitor { before node: CodeRepository -> counts << 1; });

.. code:: boo

   def twice(x as int) as int: # a comment
       return x * 2
   print "Hello ${twice(21)}"

.. code:: boogie

   procedure Twice(x: int) returns (y: int) // a comment
     ensures y == 2 * x;
   { y := x + x; }

.. code:: bqn

   # a comment
   Avg ← +´÷≠
   Avg 1‿2‿3‿4

.. code:: brainfuck

   ++++++++[>++++[>++>+++<<-]>-]>.>+. a comment

.. code:: bst

   ENTRY { author title year } {} { label }
   FUNCTION {article} { output.bibitem "a comment" write$ }
   READ

.. code:: bugs

   model { # a comment
     for (i in 1:N) { y[i] ~ dnorm(mu, tau) }
     mu ~ dnorm(0, 0.001)
   }

.. code:: c-objdump

   0000000000001139 <main>:
       1139:       55                      push   %rbp
       113a:       48 89 e5                mov    %rsp,%rbp

.. code:: ca65

   .segment "CODE" ; a comment
   start:  lda #$2A
           sta $0200
           rts

.. code:: caddyfile

   example.org {
           reverse_proxy localhost:8080
           encode gzip # a comment
   }

.. code:: cadl

   DEFINITION
       OBSERVATION[at0000] matches { -- a comment
           data matches { *}
       }

.. code:: camkes

   component Hello { /* a comment */
       control;
       provides Greet g;
   }

.. code:: capnp

   @0xbf5147cbbecf40c1;
   struct Person {
     name @0 :Text;
     age  @1 :UInt8 = 42; # a comment
   }

.. code:: capdl

   arch ia32 -- a comment
   objects {
     frame_a = frame (4k)
   }

.. code:: carbon

   package Example api; // a comment
   fn Twice(x: i32) -> i32 { return x * 2; }
   var s: String = "Hello";

.. code:: cbmbas

   10 PRINT "HELLO": REM A COMMENT
   20 A = 42: GOTO 10

.. code:: cddl

   person = { ; a comment
     name: tstr,
     ? age: uint .le 150,
   }

.. code:: cel

   // a comment
   request.auth.claims.email.endsWith("@example.org") && size(list) > 2

.. code:: ceylon

   shared void run() { // a comment
       value x = 42;
       print("Hello, ``x``!");
   }

.. code:: cfengine3

   bundle agent main
   {
     reports:
         "Hello, $(sys.host)"; # a comment
   }

.. code:: cfs

   <cfscript>
   // a comment
   x = 42;
   writeOutput("Hello #x#");
   </cfscript>

.. code:: chaiscript

   def twice(x) { return x * 2; } // a comment
   var s = "Hello ${twice(21)}"
   print(s)

.. code:: chapel

   proc twice(x: int): int { return x * 2; }
   writeln("Hello ", twice(21)); // a comment

.. code:: cirru

   defn main () ; a comment
     println "|Hello" 42

.. code:: clay

   main() { // a comment
       var x = 42;
       println("Hello ", x);
   }

.. code:: clean

   module example // a comment
   import StdEnv
   Start :: Int
   Start = twice 21 where twice x = x * 2

.. code:: clojure

   (defn greet [name] (str "Hello, " name)) ; a comment
   (map inc [1 2 3])

.. code:: clojurescript

   (ns app.core (:require [reagent.core :as r]))
   (js/console.log "Hello" 42)

.. code:: cobol

          IDENTIFICATION DIVISION.
          PROGRAM-ID. HELLO.
          PROCEDURE DIVISION.
              DISPLAY 'Hello'.
              STOP RUN.

.. code:: cobolfree

   IDENTIFICATION DIVISION.
   PROGRAM-ID. hello.
   PROCEDURE DIVISION.
   DISPLAY "Hello" *> a comment
   STOP RUN.

.. code:: codeql

   import python
   from Call c
   where c.getFunc().(Name).getId() = "eval" // a comment
   select c, "Call to eval."

.. code:: coffeescript

   square = (x) -> x * x # a comment
   console.log "Hello #{square 4}"

.. code:: comal

   PROC greet(name$) // a comment
     PRINT "Hello, ";name$
   ENDPROC greet

.. code:: componentpascal

   MODULE Example; (* a comment *)
     IMPORT Log;
     PROCEDURE Do*; BEGIN Log.String("Hello"); Log.Int(42) END Do;
   END Example.

.. code:: cplint

   heads(Coin):1/2; tails(Coin):1/2 :- toss(Coin). % a comment
   toss(coin).

.. code:: cpp-objdump

   0000000000001149 <_Z5twicei>:
       1149:       f3 0f 1e fa             endbr64
       114d:       8d 04 3f                lea    (%rdi,%rdi,1),%eax

.. code:: cpsa

   (defprotocol ns basic ; a comment
     (defrole init (vars (a b name) (n1 n2 text))
       (trace (send (enc n1 a (pubk b))) (recv (enc n1 n2 (pubk a))))))

.. code:: crmsh

   node node1 # a comment
   primitive vip ocf:heartbeat:IPaddr2 params ip=192.0.2.10 op monitor interval=10s
   property stonith-enabled=false

.. code:: croc

   local function twice(x) = x * 2 // a comment
   writeln("Hello ", twice(21))

.. code:: csound-score

   ; a comment
   f 1 0 16384 10 1
   i 1 0 2 0.5 440
   e

.. code:: css+genshitext

   ## a comment
   #if dark
   body { color: ${fg}; background: #000; }
   #end

.. code:: css+mako

   p { color: ${color}; margin: 0 1.5em; }

.. code:: css+mozpreproc

   %ifdef XP_WIN
   a:hover { color: #f00; } /* a comment */
   %endif

.. code:: css+myghty

   a { color: <% color %>; } /* a comment */
   % if bold:
   b { font-weight: bold; }

.. code:: css+php

   p { color: <?php echo $color; ?>; }

.. code:: css+ul4

   a { color: <?print color?>; } /* a comment */
   <?if bold?>b { font-weight: bold; }<?end if?>

.. code:: cypher

   MATCH (p:Person {name: 'Ada'})-[:KNOWS]->(f)
   RETURN f.name, count(*) AS n // a comment

.. code:: cython

   cdef int twice(int x):
       return x * 2  # a comment
   def main(): print(twice(21))

.. code:: d

   import std.stdio;
   void main() { writeln("Hello ", 0x2A); } // a comment

.. code:: d-objdump

   0000000000000000 <_D4main4mainFZv>:
      0:   55                      push   %rbp
      1:   48 89 e5                mov    %rsp,%rbp

.. code:: dpatch

   [Fix the greeting
   author@example.org**20240101120000] {
   hunk ./main.c 3
   -  puts("Helo");
   +  puts("Hello");
   }

.. code:: dart

   void main() {
     final names = <String>['a', 'b'];
     print('Hello ${names.length}'); // a comment
   }

.. code:: dax

   Total Sales = SUMX ( Sales, Sales[Quantity] * Sales[Price] ) // a comment

.. code:: debcontrol

   Source: hello
   Section: devel
   Build-Depends: debhelper-compat (= 13), cargo

.. code:: debsources

   deb http://deb.debian.org/debian stable main contrib
   # a comment
   deb-src http://deb.debian.org/debian stable main

.. code:: debian.sources

   Types: deb
   URIs: http://deb.debian.org/debian
   Suites: stable
   Components: main

.. code:: desktop

   [Desktop Entry]
   Name=Example
   Exec=example %U
   Terminal=false

.. code:: devicetree

   /dts-v1/;
   / {
           compatible = "acme,board";
           led@0 { reg = <0x0 0x10>; }; /* a comment */
   };

.. code:: dg

   twice = x -> x * 2  # a comment
   print $ twice 21

.. code:: dtd

   <!ELEMENT note (to, body)>
   <!ATTLIST note id ID #REQUIRED>
   <!-- a comment -->

.. code:: duel

   <script type="text/x-duel">
   // a comment
   ["div", { "class": "greeting" }, data.name]
   </script>

.. code:: dylan-lid

   library: example
   executable: example
   files: library
     example

.. code:: earl-grey

   twice(x) = x * 2 ;; a comment
   print "Hello {twice(21)}"

.. code:: easytrieve

   * a comment
   FILE PERSNL FB(150 1800)
     NAME 17 20 A
   JOB INPUT PERSNL
     PRINT REPORT1

.. code:: ebnf

   digit = "0" | "1" | "2" ;
   number = digit, { digit } ; (* a comment *)

.. code:: ecl

   // a comment
   Person := RECORD STRING20 name; UNSIGNED1 age; END;
   people := DATASET([{'Ann', 42}], Person);
   OUTPUT(people(age > 18));

.. code:: eiffel

   class HELLO create make feature
     make do print ("Hello%N") end -- a comment
   end

.. code:: elm

   main : Html msg
   main = text ("Hello " ++ String.fromInt 42) -- a comment

.. code:: elpi

   % a comment
   pred twice i:int, o:int.
   twice X Y :- Y is X * 2.

.. code:: ragel-em

   machine hello; # a comment
   action greet { puts("hi"); }
   main := ( 'hello' | 'hi' ) @greet;

.. code:: erlang

   -module(hello).
   -export([greet/1]).
   greet(Name) -> io:format("Hello, ~s~n", [Name]). % a comment

.. code:: execline

   #!/bin/execlineb -P
   foreground { echo "Hello" }
   exit 0

.. code:: ezhil

   # a comment
   பதிப்பி "வணக்கம்"
   எ = 42

.. code:: fsharp

   let twice x = x * 2 // a comment
   printfn "Hello %d" (twice 21)

.. code:: factor

   USING: io math ;
   "Hello" print 21 2 * . ! a comment

.. code:: fancy

   def twice: x { x * 2 } # a comment
   "Hello" println
   [1, 2, 3] each: |x| { x println }

.. code:: fan

   class Example { // a comment
     static Void main() { echo("Hello ${42}") }
   }

.. code:: felix

   // a comment
   fun twice (x: int) => x * 2;
   println$ "Hello " + str (twice 21);

.. code:: fennel

   (fn greet [name] (print (.. "Hello, " name))) ; a comment
   (greet :world)

.. code:: fift

   "Asm.fif" include // a comment
   <{ 42 PUSHINT }>s 1 runvmx
   ."Hello" cr

.. code:: fish

   function greet --argument name
       echo "Hello, $name" # a comment
   end

.. code:: flatline

   ; a comment
   (if (> (f "age") 18) "adult" "minor")

.. code:: floscript

   # a comment
   house main
     framer greet be active
       frame start
         do log "Hello"

.. code:: forth

   : square ( n -- n*n ) dup * ;
   5 square . \ a comment

.. code:: fortran

   program hello
     integer :: n = 42
     print *, 'Hello', n ! a comment
   end program hello

.. code:: foxpro

   LOCAL lnCount
   lnCount = 42 && a comment
   ? "Hello", lnCount

.. code:: fstar

   module Example (* a comment *)
   let twice (x: int) : int = x * 2
   let s = "Hello"

.. code:: func

   ;; a comment
   int twice(int x) inline { return x * 2; }
   () recv_internal(slice in_msg) impure { throw(42); }

.. code:: futhark

   -- a comment
   def twice (x: i32) = x * 2
   def main (xs: []i32) = map twice xs

.. code:: gcode

   G21 ; millimetres
   G1 X10.5 Y20 F1500
   M104 S200

.. code:: gap

   # a comment
   twice := x -> x * 2;;
   Print("Hello ", twice(21), "\n");

.. code:: gas

   .globl main
   main:
           movl $42, %eax # a comment
           ret

.. code:: gdscript

   extends Node
   var speed := 42.0 # a comment
   func _ready() -> void:
           print("Hello")

.. code:: genshitext

   ## a comment
   Dear ${name},
   #for item in items
     * $item
   #end

.. code:: gherkin

   Feature: Greeting
     Scenario: Say hello
       Given a user named "Ada"
       When she logs in
       Then she sees "Hello"

.. code:: gleam

   pub fn main() {
     io.println("Hello") // a comment
   }

.. code:: glsl

   #version 330 core
   uniform vec3 color;
   void main() { gl_FragColor = vec4(color, 1.0); } // a comment

.. code:: gnuplot

   set xrange [0:10]
   plot sin(x) title "sine" with lines # a comment

.. code:: golo

   module Example # a comment
   function main = |args| {
     let x = 42
     println("Hello " + x)
   }

.. code:: gooddata-cl

   # a comment
   OpenProject(id="abc123");
   UseCsv(csvDataFile="data.csv", hasHeader="true");

.. code:: googlesql

   SELECT name, COUNT(*) AS n FROM `project.dataset.table`
   WHERE id > 42 GROUP BY name; -- a comment

.. code:: gosu

   // a comment
   var x = 42
   print("Hello ${x}")
   function twice(n: int): int { return n * 2 }

.. code:: graphql

   query Hero($episode: Episode) {
     hero(episode: $episode) { name friends { name } } # a comment
   }

.. code:: graphviz

   digraph G {
     a -> b [label="edge"]; // a comment
   }

.. code:: groff

   .TH HELLO 1
   .SH NAME
   hello \- say \fBhello\fR
   .\" a comment

.. code:: gsql

   CREATE QUERY hello(VERTEX<Person> p) FOR GRAPH Social { // a comment
     Start = {p};
     PRINT Start;
   }

.. code:: hare

   // a comment
   use fmt;
   export fn main() void = { fmt::println("Hello")!; };

.. code:: haskell

   module Main where
   main :: IO ()
   main = putStrLn ("Hello " ++ show (42 :: Int)) -- a comment

.. code:: hexdump

   00000000  48 65 6c 6c 6f 0a                                 |Hello.|
   00000006

.. code:: hlsl

   float4 main(float4 pos : SV_POSITION) : SV_TARGET {
       return float4(1.0, 0.5, 0.0, 1.0); // a comment
   }

.. code:: hsail

   // a comment
   prog kernel &example(kernarg_u64 %out) {
     ld_kernarg_u64 $d0, [%out];
     ret;
   };

.. code:: hspec

   describe "twice" $ do -- a comment
     it "doubles" $ do
       twice 21 `shouldBe` 42

.. code:: html+ng2

   <ul><li *ngFor="let i of items">{{ i | uppercase }}</li></ul>

.. code:: html+mako

   <ul>% for i in items:
   <li>${i}</li>
   % endfor
   </ul>

.. code:: html+myghty

   <%args>
     name = 'World'
   </%args>
   <p>Hello, <% name %>!</p>
   % if name:
   <em>hi</em>

.. code:: html+php

   <p>Hello, <?php echo htmlspecialchars($name); ?>!</p>

.. code:: html+twig

   <ul>{% for i in items %}<li>{{ i|upper }}</li>{% endfor %}</ul>

.. code:: html+ul4

   <?note a comment?>
   <ul><?for item in items?><li><?print item?></li><?end for?></ul>

.. code:: html+velocity

   <ul>#foreach( $i in $items )<li>$i</li>#end</ul>

.. code:: haxeml

   # a comment
   -cp src
   -main Main
   --js out.js

.. code:: hylang

   (defn greet [name] (print (+ "Hello, " name))) ; a comment

.. code:: hybris

   // a comment
   function twice(x) { return x * 2; }
   println("Hello " + twice(21));

.. code:: icon

   procedure main() # a comment
     write("Hello ", 42)
     every write(1 to 3)
   end

.. code:: idl

   ; a comment
   pro hello, name
     print, 'Hello ' + name
     x = findgen(10) * 2.5
   end

.. code:: idris

   module Main
   main : IO ()
   main = putStrLn "Hello" -- a comment

.. code:: igor

   // a comment
   Function Twice(x)
     Variable x
     return x * 2
   End

.. code:: io

   // a comment
   twice := method(x, x * 2)
   "Hello" println
   twice(21) println

.. code:: ioke

   ; a comment
   twice = method(x, x * 2)
   "Hello #{twice(21)}" println

.. code:: irc

   [12:01] <ada> Hello, world
   [12:02] * bob waves

.. code:: isabelle

   theory Hello imports Main begin
   lemma "x + 0 = (x::nat)" by simp (* a comment *)
   end

.. code:: j

   NB. a comment
   avg =: +/ % #
   avg 1 2 3 4

.. code:: jags

   model { # a comment
     for (i in 1:N) { y[i] ~ dnorm(mu, 1 / sigma^2) }
     mu ~ dnorm(0, 0.001)
   }

.. code:: janet

   (defn greet [name] (print "Hello, " name)) # a comment

.. code:: jasmin

   .class public Hello ; a comment
   .super java/lang/Object
   .method public static main([Ljava/lang/String;)V
     getstatic java/lang/System/out Ljava/io/PrintStream;
     ldc "Hello"
     return
   .end method

.. code:: js+genshitext

   #if debug
   var name = "${name}"; // a comment
   #end

.. code:: javascript+mako

   var items = ${items | h};

.. code:: javascript+mozpreproc

   #ifdef DEBUG
   var level = 42; // a comment
   #endif

.. code:: javascript+myghty

   var name = "<% name %>"; // a comment
   % if debug:
   console.log(name);

.. code:: javascript+php

   var name = "<?php echo $name; ?>";

.. code:: js+ul4

   var items = <?print asjson(items)?>; // a comment
   <?if debug?>console.log(items);<?end if?>

.. code:: jcl

   //HELLO    JOB (ACCT),'NAME',CLASS=A
   //* a comment
   //STEP1    EXEC PGM=IEFBR14
   //DD1      DD DSN=MY.DATA,DISP=SHR

.. code:: jmespath

   locations[?state == 'WA'].name | sort(@) | {names: join(', ', @)}

.. code:: jsgf

   #JSGF V1.0; // a comment
   grammar example;
   public <greet> = (hello | hi) [there] <name>;

.. code:: jslt

   // a comment
   def twice(x) $x * 2
   { "name": .name, "doubled": twice(.count) }

.. code:: json5

   {
     // a comment
     name: 'rstx', count: 0x2A, trailing: [1, 2,],
   }

.. code:: jsonnet

   local twice(x) = x * 2;  // a comment
   { name: 'rstx', count: twice(21) }

.. code:: julia

   function twice(x::Int)
       return 2x # a comment
   end
   println("Hello $(twice(21))")

.. code:: juttle

   // a comment
   emit -limit 3 | put x = count() * 2 | view table

.. code:: k

   f:{x*2} / a comment
   f 1 2 3

.. code:: kal

   # a comment
   task greet(name)
     print "Hello #{name}"
   greet 'World'

.. code:: kconfig

   config EXAMPLE
           bool "Example feature"
           default y
           help
             An example.

.. code:: kmsg

   [    0.000000] Linux version 6.12.0 (gcc 14.2.0)
   [    1.234567] usb 1-1: new high-speed USB device number 2

.. code:: koka

   // a comment
   fun twice(x : int) : int
     x * 2
   fun main() println("Hello " ++ show(twice(21)))

.. code:: kuin

   ; a comment
   func main()
     var x: int :: 42
     do cui@print("Hello \{x}\n")
   end func

.. code:: kql

   StormEvents
   | where State == "TEXAS" and DamageProperty > 0
   | summarize count() by EventType // a comment

.. code:: ldapconf

   # a comment
   URI ldap://ldap.example.org
   BASE dc=example,dc=org
   SIZELIMIT 12
   REFERRALS on

.. code:: ldif

   dn: cn=Ada Lovelace,ou=people,dc=example,dc=org
   objectClass: person
   cn: Ada Lovelace

.. code:: lean

   theorem two_eq : 1 + 1 = 2 := rfl -- a comment

.. code:: lean4

   def twice (n : Nat) : Nat := 2 * n -- a comment
   #eval twice 21

.. code:: less

   @color: #f00;
   .note { color: @color; .mixin(); } // a comment

.. code:: lighttpd

   server.port = 8080
   server.document-root = "/var/www" # a comment

.. code:: limbo

   implement Hello; # a comment
   include "sys.m";
   init(nil: ref Draw->Context, nil: list of string) { sys->print("Hello %d\n", 42); }

.. code:: liquid

   {% for item in items %}{{ item.name | upcase }}{% endfor %}

.. code:: livescript

   square = (x) -> x * x # a comment
   console.log "Hello #{square 4}"

.. code:: llvm

   define i32 @twice(i32 %x) {
     %r = mul i32 %x, 2 ; a comment
     ret i32 %r
   }

.. code:: llvm-mir

   --- |
     define i32 @twice(i32 %x) { ret i32 %x }
   ...
   ---
   name: twice
   body: |
     bb.0.entry:
       %0:gpr32 = COPY $w0
       RET_ReallyLR implicit $w0
   ...

.. code:: llvm-mir-body

   bb.0.entry:
     liveins: $w0
     %0:gpr32 = COPY $w0 ; a comment
     RET_ReallyLR implicit $w0

.. code:: logtalk

   :- object(example). % a comment
     :- public(twice/2).
     twice(X, Y) :- Y is X * 2.
   :- end_object.

.. code:: lsl

   default { // a comment
       state_entry() { llSay(0, "Hello"); integer x = 42; }
   }

.. code:: macaulay2

   -- a comment
   R = QQ[x, y];
   f = x^2 + 3*y
   factor f

.. code:: mako

   <%inherit file="base.html"/>
   % for i in items:
   ${i}
   % endfor

.. code:: maql

   # a comment
   CREATE DATASET {dataset.users} VISUAL(TITLE "Users");
   CREATE ATTRIBUTE {attr.users.id} VISUAL(TITLE "Id") AS KEYS {d_users.id} FULLSET;

.. code:: mask

   // a comment
   div.greeting > h1 > 'Hello ~[name]'
   button x-tap='onClick' { 'Click' }

.. code:: mason

   <%args>
   $name => 'World'
   </%args>
   Hello, <% $name %>!
   % if ($name) {
   <p>Hi</p>
   % }

.. code:: mathematica

   f[x_] := x^2 (* a comment *)
   Table[f[i], {i, 1, 5}]

.. code:: maxima

   f(x) := x^2 + 1$ /* a comment */
   integrate(f(x), x, 0, 1);

.. code:: mcfunction

   # a comment
   say Hello
   execute as @a at @s run summon minecraft:pig ~ ~1 ~

.. code:: mcschema

   {
     // a comment
     "$schema": "http://json-schema.org/draft-07/schema",
     "type": "object",
     "properties": { "name": { "type": "string" } }
   }

.. code:: meson

   project('hello', 'c', version : '1.0')
   executable('hello', 'main.c') # a comment

.. code:: minid

   // a comment
   local function twice(x) = x * 2
   writefln("Hello ", twice(21))

.. code:: miniscript

   // a comment
   twice = function(x)
     return x * 2
   end function
   print "Hello " + twice(21)

.. code:: mips

   main:
       li $t0, 42      # a comment
       jr $ra

.. code:: modelica

   model Decay
     Real x(start = 1); // a comment
   equation
     der(x) = -x;
   end Decay;

.. code:: trac-wiki

   = Heading =
   '''bold''' and ''italic'' and [http://example.org a link]

.. code:: mojo

   fn twice(x: Int) -> Int:
       return x * 2  # a comment

.. code:: monkey

   ' a comment
   Function Main()
     Local x:Int = 42
     Print "Hello " + x
   End

.. code:: monte

   # a comment
   def twice(x :Int) :Int { return x * 2 }
   traceln(`Hello ${twice(21)}`)

.. code:: moocode

   "a comment";
   x = 42;
   player:tell("Hello ", x);
   if (x > 1) return x * 2; endif

.. code:: mosel

   model Example ! a comment
     uses "mmxprs"
     declarations x: mpvar end-declarations
     maximize(2 * x)
   end-model

.. code:: mozhashpreproc

   #filter substitution
   #define NAME value
   #ifdef DEBUG
   @NAME@
   #endif

.. code:: mozpercentpreproc

   %filter substitution
   %define NAME value
   %ifdef DEBUG
   @NAME@
   %endif

.. code:: mscgen

   msc { # a comment
     a, b;
     a -> b [label = "hello"];
     b => a [label = "reply"];
   }

.. code:: mupad

   // a comment
   twice := x -> x * 2:
   print("Hello", twice(21));

.. code:: mxml

   <?xml version="1.0"?>
   <s:Application xmlns:s="library://ns.adobe.com/flex/spark">
     <fx:Script><![CDATA[ var n:int = 42; ]]></fx:Script>
   </s:Application>

.. code:: myghty

   <%args>
     name = 'World'
   </%args>
   Hello, <% name %>!
   % if name:
   %   pass

.. code:: mysql

   SELECT `name`, COUNT(*) AS n FROM users
   WHERE id > 42 GROUP BY `name`; # a comment

.. code:: nasm

   section .text
   global _start
   _start: mov eax, 42 ; a comment
           ret

.. code:: ncl

   ; a comment
   begin
     x = (/1, 2, 3/) * 2.5
     print("Hello " + dimsizes(x))
   end

.. code:: nemerle

   // a comment
   def twice(x : int) : int { x * 2 }
   System.Console.WriteLine($"Hello $(twice(21))");

.. code:: nestedtext

   # a comment
   name: Ann
   languages:
     - Python
     - Rust
   notes:
     > a multiline
     > string

.. code:: newlisp

   ; a comment
   (define (twice x) (* x 2))
   (println "Hello " (twice 21))

.. code:: newspeak

   class Hello = ( "a comment" ) (
     public greet = ( ^'Hello', 42 printString )
   )

.. code:: nginx

   server {
       listen 80;
       location / { proxy_pass http://127.0.0.1:8080; } # a comment
   }

.. code:: nimrod

   proc twice(x: int): int = x * 2 # a comment
   echo "Hello ", twice(21)

.. code:: nit

   # a comment
   fun twice(x: Int): Int do return x * 2
   print "Hello {twice(21)}"

.. code:: nixos

   { pkgs ? import <nixpkgs> {} }:
   pkgs.mkShell { buildInputs = [ pkgs.cargo ]; } # a comment

.. code:: nsis

   Name "Example"
   Section "Install"
     SetOutPath $INSTDIR ; a comment
   SectionEnd

.. code:: numba_ir

   label 0:
       a = arg(0, name=a)                       ['a']
       $const4.1 = const(int, 2)                ['$const4.1']
       $8return_value.3 = a * $const4.1         ['$8return_value.3', 'a']
       return $8return_value.3                  ['$8return_value.3']

.. code:: nusmv

   MODULE main -- a comment
   VAR state : {idle, busy};
   ASSIGN init(state) := idle;
   SPEC AG (state = busy -> AF state = idle)

.. code:: objdump

   0000000000001139 <main>:
       1139:       55                      push   %rbp
       113a:       c3                      ret

.. code:: objdump-nasm

   00000000  B82A000000        mov eax,0x2a
   00000005  C3                ret

.. code:: objective-j

   @implementation Hello : CPObject // a comment
   - (void)greet { CPLog(@"Hello %d", 42); }
   @end

.. code:: ocaml

   let twice x = x * 2 (* a comment *)
   let () = Printf.printf "Hello %d\n" (twice 21)

.. code:: octave

   function y = twice(x)
     y = x * 2; % a comment
   end

.. code:: odin

   -- a comment
   file_1 = <"example.adl">
   items = <
     ["a"] = <1, 2.5>
   >

.. code:: ooc

   // a comment
   twice: func (x: Int) -> Int { x * 2 }
   "Hello %d" printfln(twice(21))

.. code:: opa

   // a comment
   function twice(x) { x * 2 }
   Server.start(Server.http, { title: "Hello", page: function() { <h1>Hello</h1> } })

.. code:: openedge

   DEFINE VARIABLE n AS INTEGER NO-UNDO INITIAL 42.
   DISPLAY "Hello" n. /* a comment */

.. code:: openscad

   difference() {
     cube([10, 10, 10], center = true); // a comment
     sphere(r = 6.5);
   }

.. code:: org

   * TODO Write the docs                                          :work:
   Some *bold* and /italic/ text.
   #+BEGIN_SRC python
   print(1)
   #+END_SRC

.. code:: pacmanconf

   [options]
   HoldPkg = pacman glibc
   # a comment
   [core]
   Include = /etc/pacman.d/mirrorlist

.. code:: pan

   # a comment
   object template example;
   "/system/name" = "node01";
   variable X = 42;

.. code:: parasail

   // a comment
   func Twice(X : Univ_Integer) -> Univ_Integer is
      return X * 2;
   end func Twice;

.. code:: pawn

   // a comment
   main() {
       new x = 42;
       printf("Hello %d\n", x);
   }

.. code:: pddl

   (define (domain example) ; a comment
     (:predicates (at ?x ?y))
     (:action move :parameters (?x ?from ?to)
       :precondition (at ?x ?from) :effect (and (at ?x ?to) (not (at ?x ?from)))))

.. code:: peg

   Expr <- Term ('+' Term)*
   Term <- [0-9]+  # a comment

.. code:: perl

   use strict;
   my @names = qw(a b);
   print "Hello, $names[0]\n" if $#names > 0; # a comment

.. code:: phix

   -- a comment
   function twice(integer x) return x * 2 end function
   printf(1, "Hello %d\n", twice(21))

.. code:: pig

   -- a comment
   users = LOAD 'users.csv' USING PigStorage(',') AS (name:chararray, age:int);
   adults = FILTER users BY age > 18;
   DUMP adults;

.. code:: pkgconfig

   prefix=/usr
   libdir=${prefix}/lib
   Name: rstx
   Libs: -L${libdir} -lrstx

.. code:: pointless

   -- a comment
   twice(x) = x * 2
   output = println("Hello " ++ toString(twice(21)))

.. code:: pony

   actor Main // a comment
     new create(env: Env) =>
       env.out.print("Hello " + (21 * 2).string())

.. code:: postgres-explain

   Seq Scan on users  (cost=0.00..35.50 rows=2550 width=4) (actual time=0.010..0.012 rows=3 loops=1)
     Filter: (id > 1)
   Planning Time: 0.050 ms
   Execution Time: 0.030 ms

.. code:: postscript

   %!PS
   /Helvetica findfont 12 scalefont setfont
   72 720 moveto (Hello) show showpage

.. code:: pov

   // a comment
   #declare R = 2.5;
   sphere { <0, 1, 0>, R pigment { color rgb <1, 0, 0> } }

.. code:: powershell

   $count = 42 # a comment
   Get-ChildItem -Path . | Where-Object { $_.Length -gt $count }

.. code:: praat

   # a comment
   sound = Create Sound from formula: "tone", 1, 0, 1, 44100, "sin(2*pi*440*x)"
   writeInfoLine: "Hello ", 42

.. code:: procfile

   web: bundle exec rails server -p $PORT
   worker: bundle exec sidekiq

.. code:: prolog

   parent(tom, bob).
   grandparent(X, Z) :- parent(X, Y), parent(Y, Z). % a comment

.. code:: promql

   sum(rate(http_requests_total{job="api"}[5m])) by (status) # a comment

.. code:: properties

   # a comment
   app.name = rstx
   app.count : 42

.. code:: protobuf

   syntax = "proto3";
   message Person {
     string name = 1; // a comment
     int32 age = 2;
   }

.. code:: prql

   from employees
   filter age > 42
   select {name, age} # a comment

.. code:: ptx

   .version 7.0
   .target sm_80
   .visible .entry kernel(.param .u64 p) { ret; } // a comment

.. code:: puppet

   package { 'nginx':
     ensure => installed, # a comment
   }

.. code:: purescript

   module Main where
   main :: Effect Unit
   main = log ("Hello " <> show 42) -- a comment

.. code:: pypylog

   [2f1dd6c3b8b2] {jit-log-opt-loop
   # Loop 0 : loop with 19 ops
   [p0, p1]
   +50: i2 = int_add(i1, 1)
   [2f1dd6c3c9f4] jit-log-opt-loop}

.. code:: python2

   print "Hello", 42L  # a comment
   exec "x = 1"

.. code:: py2tb

   Traceback (most recent call last):
     File "example.py", line 1, in <module>
       print 1/0
   ZeroDivisionError: integer division or modulo by zero

.. code:: py+ul4

   ## a comment
   <?for i in range(3)?>
   print(<?print i?>)
   <?end for?>

.. code:: q

   f:{x*2} / a comment
   f til 5

.. code:: qbasic

   DIM count AS INTEGER
   count = 42 ' a comment
   PRINT "Hello"; count

.. code:: qlik

   // a comment
   LET vToday = Today();
   Sales: LOAD Region, Sum(Amount) AS Total FROM [sales.qvd] (qvd) GROUP BY Region;

.. code:: qml

   import QtQuick 2.0 // a comment
   Rectangle {
       width: 200; color: "red"
       Text { text: "Hello " + 42 }
   }

.. code:: qvto

   modeltype UML uses 'http://www.eclipse.org/uml2/2.0.0/UML'; -- a comment
   transformation Example(in src : UML, out dst : UML);
   main() { src.rootObjects()[UML::Model]->map toModel(); }

.. code:: racket

   #lang racket
   (define (twice x) (* x 2)) ; a comment
   (displayln (twice 21))

.. code:: ragel

   action dgt { printf("DGT: %c\n", fc); } # a comment
   main := ( digit+ @dgt | space )*;

.. code:: ragel-c

   %%{
     machine hello; # a comment
     main := 'hello' @{ puts("hi"); };
   }%%
   int main(void) { %% write exec; return 0; }

.. code:: ragel-cpp

   %%{
     machine hello; # a comment
     main := 'hello' @{ std::cout << "hi"; };
   }%%
   int main() { %% write exec; return 0; }

.. code:: ragel-d

   %%{
     machine hello; # a comment
     main := 'hello' @{ writeln("hi"); };
   }%%
   void main() { %% write exec; }

.. code:: ragel-java

   %%{
     machine hello; # a comment
     main := 'hello' @{ System.out.println("hi"); };
   }%%
   class Hello { void run() { %% write exec; } }

.. code:: ragel-ruby

   %%{
     machine hello; # a comment
     main := 'hello' @{ puts "hi" };
   }%%
   def run(data) %% write exec; end

.. code:: rd

   \name{twice}
   \title{Twice a Number}
   \usage{twice(x)} % a comment

.. code:: reasonml

   let twice = x => x * 2; /* a comment */
   Js.log("Hello " ++ string_of_int(twice(21)));

.. code:: redcode

   ;name Imp
   ;author A. K. Dewdney
           MOV 0, 1
           DAT #0, #0

.. code:: registry

   Windows Registry Editor Version 5.00

   [HKEY_CURRENT_USER\Software\Example]
   "Count"=dword:0000002a

.. code:: rego

   package example
   default allow := false
   allow if input.user == "admin" # a comment

.. code:: rng-compact

   # a comment
   element person {
     attribute age { xsd:integer }?,
     element name { text }
   }

.. code:: rell

   // a comment
   entity user { name: text; age: integer = 42; }
   query get_users() = user @* { .age > 18 } ( .name );

.. code:: resourcebundle

   root:table { // a comment
       greeting:string { "Hello" }
       count:int { 42 }
   }

.. code:: rexx

   /* a comment */
   say "Hello" 42
   do i = 1 to 3
     say i * 2
   end

.. code:: ride

   # a comment
   {-# STDLIB_VERSION 6 #-}
   let x = 42
   sigVerify(tx.bodyBytes, tx.proofs[0], tx.senderPublicKey)

.. code:: rita

   # a comment
   {WORD("Hello"), NUM?}->MARK("GREETING")

.. code:: roboconf-graph

   # a comment
   VM {
     installer: target;
     children: Tomcat;
   }

.. code:: roboconf-instances

   # a comment
   instance of VM {
     name: vm1;
     instance of Tomcat { name: tomcat1; }
   }

.. code:: coq

   Theorem plus_O_n : forall n : nat, 0 + n = n.
   Proof. intros n. reflexivity. Qed. (* a comment *)

.. code:: spec

   Name:           hello
   Version:        1.0
   %description
   An example.
   %build
   make %{?_smp_mflags}

.. code:: rql

   Any X WHERE X is Person, X name "Ann", X age > 18 ORDERBY X

.. code:: rsl

   scheme EXAMPLE = class
     value twice : Int -> Int
     twice(x) is x * 2
   end

.. code:: splus

   twice <- function(x) x * 2 # a comment
   print(twice(c(1, 2, 3)))

.. code:: sarl

   agent Hello { // a comment
     uses Logging
     on Initialize { info("Hello " + 42) }
   }

.. code:: sas

   data work.example;
     set sashelp.class;
     bmi = weight / height**2; /* a comment */
   run;

.. code:: savi

   :actor Main // a comment
     :new (env Env)
       env.out.print("Hello \(42)")

.. code:: scala

   object Main extends App {
     val names = List("a", "b")
     println(s"Hello ${names.size}") // a comment
   }

.. code:: scdoc

   example(1)

   ; a comment

   # NAME

   example - say *hello* to _the world_

.. code:: scilab

   function y = twice(x)
     y = x * 2; // a comment
   endfunction

.. code:: scss

   $color: #f00;
   .note { color: $color; &:hover { color: darken($color, 10%); } } // a comment

.. code:: sed

   s/foo/bar/g
   /^#/d

.. code:: shexc

   PREFIX ex: <http://example.org/> # a comment
   ex:Person {
     ex:name xsd:string ;
     ex:age xsd:integer ?
   }

.. code:: sieve

   require "fileinto";
   if header :contains "subject" "rstx" { fileinto "rstx"; } # a comment

.. code:: silver

   // a comment
   method twice(x: Int) returns (y: Int)
     ensures y == 2 * x
   { y := x + x }

.. code:: singularity

   # a comment
   Bootstrap: docker
   From: debian:stable
   %post
       apt-get update
   %runscript
       echo "Hello"

.. code:: smali

   .class public Lcom/example/Hello;
   .method public static main([Ljava/lang/String;)V
       const/4 v0, 0x2
       return-void
   .end method

.. code:: smalltalk

   | n |
   n := 42.
   Transcript show: 'Hello ', n printString. "a comment"

.. code:: sgf

   (;GM[1]FF[4]SZ[19]PB[Black]PW[White]
   ;B[pd];W[dp];B[qp]C[a comment])

.. code:: smithy

   namespace example.weather
   service Weather { version: "2006-03-01" } // a comment

.. code:: snbt

   {name: "Steve", health: 20.0f, level: 42, items: [B; 1b, 2b], flags: {sneaking: 0b}}

.. code:: snobol

   * a comment
           OUTPUT = 'Hello'
           X = 42
   LOOP    X = X - 1    :S(LOOP)
   END

.. code:: solidity

   pragma solidity ^0.8.0;
   contract Counter { uint256 public count = 42; } // a comment

.. code:: androidbp

   cc_library {
       name: "libexample", // a comment
       srcs: ["example.c"],
       shared_libs: ["liblog"],
   }

.. code:: sophia

   // a comment
   contract Example =
     entrypoint twice(x : int) : int = x * 2
     entrypoint hello() = "Hello"

.. code:: sparql

   PREFIX foaf: <http://xmlns.com/foaf/0.1/>
   SELECT ?name WHERE { ?p foaf:name ?name } LIMIT 10 # a comment

.. code:: spice

   // a comment
   f<int> twice(int x) { return x * 2; }
   f<int> main() { printf("Hello %d\n", twice(21)); }

.. code:: squidconf

   http_port 3128
   acl localnet src 10.0.0.0/8 # a comment
   http_access allow localnet

.. code:: srcinfo

   pkgbase = hello
           pkgdesc = An example
           pkgver = 1.0
           depends = glibc

.. code:: stan

   data { int<lower=0> N; vector[N] y; }
   model { y ~ normal(0, 1); } // a comment

.. code:: stata

   sysuse auto, clear
   regress price mpg weight // a comment

.. code:: supercollider

   SynthDef(\sine, { |freq = 440| Out.ar(0, SinOsc.ar(freq) * 0.1) }).add; // a comment

.. code:: systemd

   [Unit]
   Description=Example service

   [Service]
   ExecStart=/usr/bin/example --port 8080

.. code:: systemverilog

   module counter(input logic clk, output logic [7:0] q);
     always_ff @(posedge clk) q <= q + 8'd1; // a comment
   endmodule

.. code:: tablegen

   class Inst<string asm> { string AsmString = asm; }
   def ADD : Inst<"add $dst, $src">; // a comment

.. code:: tact

   // a comment
   contract Counter {
       val: Int = 42;
       receive("increment") { self.val += 1; }
   }

.. code:: tal

   ( a comment )
   |0100 #2a #18 DEO
   @hello "Hello 0a $1
   BRK

.. code:: tap

   TAP version 13
   1..2
   ok 1 - parses
   not ok 2 - writes # TODO later

.. code:: tasm

   .model small
   .code
   start: mov ax, 42 ; a comment
   end start

.. code:: tcl

   proc twice {x} { return [expr {$x * 2}] } ;# a comment
   puts "Hello [twice 21]"

.. code:: tcsh

   set count = 42
   if ($count > 0) echo "Hello $count" # a comment

.. code:: teal

   -- a comment
   local function twice(x: integer): integer return x * 2 end
   print("Hello " .. twice(21))

.. code:: teratermmacro

   ; a comment
   connect 'host.example.org:22 /ssh'
   wait 'login:'
   sendln 'user'
   x = 42

.. code:: termcap

   vt100|dec vt100:\
       :co#80:li#24:cl=\E[H\E[J:am:

.. code:: terminfo

   vt100|dec vt100,
       am, cols#80, lines#24,
       clear=\E[H\E[J,

.. code:: ti

   // a comment
   .users = [{name: 'Ann', age: 42}];
   .users.filter(|u| u.age > 18).map(|u| u.name);

.. code:: thrift

   namespace py example
   struct Person { 1: required string name, 2: optional i32 age = 42 } // a comment

.. code:: tlb

   // a comment
   bool_false$0 = Bool;
   bool_true$1 = Bool;
   message#_ {X:Type} info:CommonMsgInfo init:(Maybe Bool) body:X = Message X;

.. code:: tls

   struct { // a comment
       uint16 length;
       opaque data<0..2^16-1>;
   } Example;

.. code:: todotxt

   (A) 2026-12-11 Release rstx +rstx @work due:2026-12-12
   x 2026-12-10 Release rubricator +rubricator

.. code:: trafficscript

   # a comment
   $path = http.getPath();
   if (string.startsWith($path, "/admin")) { http.redirect("/login"); }

.. code:: tsql

   DECLARE @count INT = 42; -- a comment
   SELECT TOP 10 [name] FROM dbo.users WHERE id > @count;

.. code:: tsx

   const App = ({ name }: { name: string }) => <p>Hello, {name}</p>; // a comment

.. code:: turtle

   @prefix ex: <http://example.org/> . # a comment
   ex:ann a ex:Person ;
       ex:name "Ann"@en ;
       ex:age 42 .

.. code:: twig

   {% for item in items %}{{ item.name|upper }}{% endfor %}{# a comment #}

.. code:: typoscript

   # a comment
   page = PAGE
   page.10 = TEXT
   page.10.value = Hello
   page.10.wrap = <h1>|</h1>

.. code:: typoscriptcssdata

   /* a comment */
   a { color: {$styles.color}; }

.. code:: typoscripthtmldata

   <div class="title">{$title}</div>
   <!-- a comment -->

.. code:: typst

   = Introduction
   // a comment
   #let twice(x) = x * 2
   Hello *world*, $x^2$ is #twice(21).

.. code:: ucode

   {% let x = 42; %}
   Hello {{ x }}

.. code:: ul4

   <?note a comment?>
   <?for i in range(3)?><?print i + 1?><?end for?>

.. code:: unicon

   procedure main() # a comment
     local x := 42
     write("Hello ", x * 2)
   end

.. code:: unixconfig

   root:x:0:0:root:/root:/bin/bash
   # a comment

.. code:: urlencoded

   name=Ada+Lovelace&count=42&lang=en%2Dus

.. code:: usd

   #usda 1.0
   def Xform "World" { double3 xformOp:translate = (0, 1, 0) } # a comment

.. code:: vala

   void main () {
       int count = 42; // a comment
       print ("Hello %d\n", count);
   }

.. code:: vb.net

   Module Hello
       Sub Main()
           Console.WriteLine("Hello " & 42) ' a comment
       End Sub
   End Module

.. code:: vbscript

   Dim count
   count = 42 ' a comment
   MsgBox "Hello " & count

.. code:: vcl

   vcl 4.0;
   sub vcl_recv { # a comment
       if (req.url ~ "^/admin") { return (pass); }
   }

.. code:: vclsnippets

   if (req.url ~ "^/static") { # a comment
       unset req.http.Cookie;
       return (hash);
   }

.. code:: vctreestatus

   M       src/main.c
   ?       notes.txt
   A  +    lib/new.c

.. code:: velocity

   #foreach( $i in $items )$i.name#end ## a comment

.. code:: verifpal

   // a comment
   attacker[active]
   principal Alice[ knows private a; ga = G^a ]
   Alice -> Bob: ga
   queries[ confidentiality? a ]

.. code:: verilog

   module counter(input clk, output reg [7:0] q);
     always @(posedge clk) q <= q + 8'd1; // a comment
   endmodule

.. code:: vgl

   ; a comment
   proc twice(x)
     return x * 2
   endproc

.. code:: vhdl

   entity counter is
     port (clk : in std_logic; q : out unsigned(7 downto 0)); -- a comment
   end entity;

.. code:: visualprolog

   % a comment
   implement main
   clauses
       run() :- stdio::write("Hello ", 42), stdio::nl.
   end implement main

.. code:: visualprologgrammar

   % a comment
   grammar example
   nonterminals
       greeting
   rules
       greeting ==> [hello].
   end grammar example

.. code:: vue

   <template><p>{{ message }}</p></template>
   <script>export default { data() { return { message: 'Hello' } } }</script>

.. code:: vyper

   @external
   def twice(x: uint256) -> uint256:
       return x * 2  # a comment

.. code:: wdiff

   The [-old-] {+new+} text.

.. code:: webidl

   [Exposed=Window]
   interface Greeter { undefined greet(DOMString name); }; // a comment

.. code:: wast

   (module
     (func $twice (param i32) (result i32) local.get 0 i32.const 2 i32.mul) ;; a comment
     (export "twice" (func $twice)))

.. code:: wgsl

   @fragment
   fn main() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 0.5, 0.0, 1.0); } // a comment

.. code:: whiley

   // a comment
   function twice(int x) -> (int y)
   ensures y == 2 * x:
       return x * 2

.. code:: wowtoc

   ## Interface: 100200
   ## Title: Example
   # a comment
   Example.lua

.. code:: wren

   // a comment
   class Greeter {
     static greet(name) { System.print("Hello %(name)") }
   }
   Greeter.greet("World")

.. code:: x10

   // a comment
   public class Hello {
     public static def main(args: Rail[String]) { Console.OUT.println("Hello " + 42); }
   }

.. code:: xml+mako

   ## a comment
   <items>
   % for x in items:
     <item name="${x.name}"/>
   % endfor
   </items>

.. code:: xml+myghty

   <items>
   % for x in items:
     <item name="<% x %>"/>
   </items>

.. code:: xml+php

   <items><?php foreach ($items as $i) { echo "<item>$i</item>"; } ?></items>

.. code:: xml+ul4

   <items><?for x in items?><item name="<?print x?>"/><?end for?></items>

.. code:: xml+velocity

   ## a comment
   <items>#foreach($x in $items)<item name="$x.name"/>#end</items>

.. code:: xorg.conf

   Section "Device"
       Identifier "Card0"
       Driver     "amdgpu" # a comment
   EndSection

.. code:: xtend

   // a comment
   class Hello {
     def static void main(String[] args) { println('''Hello «42»''') }
   }

.. code:: extempore

   (bind-func twice:[i64,i64]* ; a comment
     (lambda (x) (* x 2)))
   (println "Hello" (twice 21))

.. code:: xul+mozpreproc

   #ifdef XP_WIN
   <window id="main" title="Hello"/>
   #endif

.. code:: yang

   module example {
     namespace "urn:example";
     leaf count { type uint8; default 42; } // a comment
   }

.. code:: yara

   rule example {
     strings: $a = "Hello" nocase // a comment
     condition: $a
   }

.. code:: zeek

   event zeek_init() {
       print "Hello"; # a comment
   }

.. code:: zephir

   namespace Example; // a comment
   class Greeter {
       public function greet(string name) -> string { return "Hello " . name; }
   }

.. code:: zone

   $ORIGIN example.org.
   @   3600 IN SOA ns1 admin 1 7200 3600 1209600 3600
   www      IN A   192.0.2.1 ; a comment

.. code:: antlr-objc

   grammar Expr;
   options { language = ObjC; }
   expr : INT { NSLog(@"%d", 1); } ; // a comment

.. code:: arduino

   void setup() { pinMode(13, OUTPUT); } // a comment
   void loop() { digitalWrite(13, HIGH); delay(1000); }

.. code:: aspectj

   public aspect Logging { // a comment
       pointcut calls(): call(* *.greet(..));
       before(): calls() { System.out.println("Hi"); }
   }

.. code:: asymptote

   size(100); // a comment
   draw(unitcircle, red);
   label("$x$", (1, 0), E);

.. code:: basemake

   CC = gcc # a comment
   all: main.o
           $(CC) -o main main.o

.. code:: charmci

   mainmodule hello { // a comment
     mainchare Main { entry Main(CkArgMsg *m); };
   };

.. code:: common-lisp

   (defun square (x) (* x x)) ; a comment
   (format t "~a~%" (square 4))

.. code:: cryptol

   square : [8] -> [8] // a comment
   square x = x * x
   property squareThree = square 3 == 9

.. code:: css+lasso

   body { color: [$color]; } /* a comment */

.. code:: css+ruby

   body { color: <%= @color %>; } /* a comment */

.. code:: cuda

   __global__ void add(int *a) { a[threadIdx.x] += 1; } // a comment
   add<<<1, 32>>>(d_a);

.. code:: dylan

   define method square (x :: <integer>) => (y :: <integer>) // a comment
     x * x
   end method;

.. code:: ec

   class Hello : Application { void Main() { PrintLn("Hello"); } } // a comment

.. code:: elixir

   defmodule Greeter do # a comment
     def greet(name), do: "Hello #{name}"
   end
   IO.puts Greeter.greet(:world)

.. code:: emacs-lisp

   (defun greet (name) ; a comment
     (message "Hello %s" name))

.. code:: erb

   <% if @user %>Hello <%= @user.name %><% end %> <%# a comment %>

.. code:: evoque

   $begin{greeting}Hello ${name}!$end{greeting} #[ a comment ]#

.. code:: freefem

   mesh Th = square(10, 10); // a comment
   fespace Vh(Th, P1);
   Vh u = x * y;

.. code:: html+evoque

   <p>Hello ${name}</p> $if{admin}<b>admin</b>$fi <!-- a comment -->

.. code:: html+lasso

   <p>[ 'Hello ' + $name ]</p> <!-- a comment -->

.. code:: inform6

   [ Main; print "Hello, world!^"; ]; ! a comment

.. code:: javascript+lasso

   var count = [ $count ]; // a comment

.. code:: javascript+ruby

   var count = <%= @count %>; // a comment

.. code:: lasso

   local(name = 'World') // a comment
   'Hello, ' + #name

.. code:: lilypond

   \relative c' { c4 d e f | g1 } % a comment

.. code:: logos

   %hook SpringBoard // a comment
   - (void)applicationDidFinishLaunching:(id)app { %orig; }
   %end

.. code:: luau

   local function square(x: number): number -- a comment
     return x * x
   end

.. code:: matlab

   function y = square(x) % a comment
     y = x .^ 2;
   end

.. code:: modula2

   MODULE Hello; (* a comment *)
   FROM InOut IMPORT WriteString;
   BEGIN WriteString("Hello") END Hello.

.. code:: moonscript

   square = (x) -> x * x -- a comment
   print square 4

.. code:: mql

   int OnInit() { Print("Hello"); return INIT_SUCCEEDED; } // a comment

.. code:: nesc

   module BlinkC { uses interface Leds; } // a comment
   implementation { event void Boot.booted() { call Leds.led0On(); } }

.. code:: numpy

   import numpy as np # a comment
   a = np.arange(10).reshape(2, 5)
   print(a.sum())

.. code:: objective-c

   #import <Foundation/Foundation.h>
   @interface Greeter : NSObject // a comment
   - (void)greet:(NSString *)name;
   @end

.. code:: objective-c++

   @implementation Greeter // a comment
   - (void)greet { std::cout << "Hello"; }
   @end

.. code:: omg-idl

   module Example { // a comment
     interface Greeter { string greet(in string name); };
   };

.. code:: perl6

   sub square(Int $x --> Int) { $x * $x } # a comment
   say square(4);

.. code:: pike

   int main() { write("Hello\n"); return 0; } // a comment

.. code:: promela

   active proctype main() { int x = 0; /* a comment */
     do :: x < 3 -> x++ :: else -> break od }

.. code:: ragel-objc

   %%{ machine hello; main := 'hello' @{ NSLog(@"hi"); }; }%%

.. code:: rhtml

   <p><%= @name %></p> <% if true %>yes<% end %> <!-- a comment -->

.. code:: scheme

   (define (square x) (* x x)) ; a comment
   (display (square 4))

.. code:: shen

   (define square X -> (* X X)) \* a comment *\

.. code:: slurm

   #!/bin/bash
   #SBATCH --job-name=test
   #SBATCH --ntasks=4
   srun hostname # a comment

.. code:: sp

   public void OnPluginStart() { PrintToServer("Hello"); } // a comment

.. code:: swig

   %module example // a comment
   %{
   #include "example.h"
   %}
   extern int square(int x);

.. code:: tads3

   #include <adv3.h>
   hello: Thing 'hello' 'Hello' "A greeting. " // a comment
   ;

.. code:: vim

   " a comment
   let g:name = 'World'
   function! Greet()
     echo 'Hello ' . g:name
   endfunction

.. code:: xml+evoque

   <greeting name="${name}">$if{loud}!$fi</greeting>

.. code:: xml+lasso

   <greeting>[ $name ]</greeting> <!-- a comment -->

.. code:: xml+ruby

   <greeting><%= @name %></greeting> <!-- a comment -->

.. code:: xslt

   <xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
     <xsl:template match="/"><xsl:value-of select="name"/></xsl:template> <!-- a comment -->
   </xsl:stylesheet>

.. code:: arturo

   ; a comment
   greet: function [name][print ["Hello" name]]
   greet "World"

.. code:: aspx-cs

   <%@ Page Language="C#" %>
   <p><%= DateTime.Now.Year %></p> <%-- a comment --%>

.. code:: aspx-vb

   <%@ Page Language="VB" %>
   <p><%= Now.Year %></p> <%-- a comment --%>

.. code:: bibtex

   % a comment
   @article{knuth1984,
     author = {Donald E. Knuth},
     title = "Literate Programming",
     year = 1984,
   }

.. code:: cfc

   <cfcomponent> <!--- a comment --->
     <cffunction name="greet" returntype="string"><cfreturn "Hello"></cffunction>
   </cfcomponent>

.. code:: cfm

   <cfset name = "World"> <!--- a comment --->
   <cfoutput><p>Hello #name#</p></cfoutput>

.. code:: cheetah

   ## a comment
   #for $name in $names
   Hello $name!
   #end for

.. code:: cr

   # a comment
   def greet(name : String) : String
     "Hello #{name}"
   end
   puts greet("World")

.. code:: csound

   instr 1 ; a comment
     aSig oscili 0.5, p4
     outs aSig, aSig
   endin

.. code:: csound-document

   <CsoundSynthesizer>
   <CsInstruments>
   instr 1 ; a comment
     out oscili(0.5, 440)
   endin
   </CsInstruments>
   <CsScore>
   i 1 0 1
   </CsScore>
   </CsoundSynthesizer>

.. code:: css+smarty

   {* a comment *}
   body { color: {$color}; }

.. code:: dasm16

   ; a comment
   SET A, 0x30
   :loop ADD A, 1
   IFN A, 0x40
       SET PC, loop

.. code:: delphi

   program Hello; { a comment }
   begin
     WriteLn('Hello, World'); // another
   end.

.. code:: doscon

   C:\> rem a comment
   C:\> echo Hello
   Hello

.. code:: dylan-console

   ? define variable *x* = 42;
   ? *x* + 1;
   => 43

.. code:: email

   From: Alice <alice@example.org>
   To: Bob <bob@example.org>
   Subject: Hello

   Hello Bob,
   > a quoted line

.. code:: erl

   1> X = 42. % a comment
   42
   2> lists:sum([1, 2, 3]).
   6

.. code:: fortranfixed

   C     A COMMENT
         PROGRAM HELLO
         PRINT *, 'HELLO'
         END

.. code:: gap-console

   gap> # a comment
   gap> Factorial(5);
   120

.. code:: genshi

   <p xmlns:py="http://genshi.edgewall.org/" py:if="name">Hello ${name}</p>

.. code:: gst

   <% var x = 42 %> <%-- a comment --%>
   <p>${x}</p>

.. code:: haml

   -# a comment
   %p.greeting= "Hello #{name}"
   %ul
     - items.each do |item|
       %li= item

.. code:: haxe

   class Main { // a comment
     static function main() { trace("Hello"); }
   }

.. code:: html+cheetah

   <p>Hello $name</p> ## a comment

.. code:: html+genshi

   <p py:if="name">Hello ${name}</p> <!-- a comment -->

.. code:: html+smarty

   <p>Hello {$name|escape}</p> {* a comment *}

.. code:: http

   GET /index.html HTTP/1.1
   Host: example.org
   Accept: text/html

.. code:: i6t

   @Purpose: A comment.
   @p Greeting.
   @c
   [ Greet; print "Hello"; ];

.. code:: iex

   iex(1)> Enum.sum([1, 2, 3]) # a comment
   6

.. code:: inform7

   "Hello" by Alice

   [A comment.]
   The Kitchen is a room. "A small kitchen."

.. code:: javascript+cheetah

   var name = "$name"; ## a comment

.. code:: javascript+smarty

   var name = "{$name}"; {* a comment *}

.. code:: jlcon

   julia> sum([1, 2, 3]) # a comment
   6

.. code:: jsonld

   {
     "@context": "https://schema.org",
     "@type": "Person",
     "name": "Alice"
   }

.. code:: jsp

   <%@ page contentType="text/html" %>
   <p><%= request.getParameter("name") %></p> <%-- a comment --%>

.. code:: literate-agda

   A comment in prose.

   \begin{code}
   data Nat : Set where
     zero : Nat
     suc  : Nat -> Nat
   \end{code}

.. code:: literate-cryptol

   A comment in prose.

   > double : [8] -> [8]
   > double x = x + x

.. code:: literate-haskell

   A comment in prose.

   > square :: Int -> Int
   > square x = x * x

.. code:: literate-idris

   A comment in prose.

   > double : Nat -> Nat
   > double x = x + x

.. code:: maple

   # a comment
   f := x -> x^2 + 1;
   int(f(x), x = 0 .. 1);

.. code:: matlabsession

   >> x = magic(3) % a comment

   x =

        8     1     6

.. code:: mime

   Content-Type: multipart/mixed; boundary="frontier"
   MIME-Version: 1.0

   --frontier
   Content-Type: text/plain

   Hello
   --frontier--

.. code:: nodejsrepl

   > [1, 2, 3].map(x => x * 2) // a comment
   [ 2, 4, 6 ]

.. code:: notmuch

   message{ id:1 depth:0 match:1 excluded:0 filename:/mail/1
   header{
   Alice <alice@example.org> (today) (inbox)
   Subject: Hello
   header}
   body{
   part{ ID: 1, Content-type: text/plain
   Hello
   part}
   body}
   message}

.. code:: output

   Hello, World
   2 files changed

.. code:: plpgsql

   CREATE FUNCTION add(a integer, b integer) RETURNS integer AS $$
   BEGIN -- a comment
     RETURN a + b;
   END;
   $$ LANGUAGE plpgsql;

.. code:: portugol

   algoritmo "ola"
   // a comment
   var x: inteiro
   inicio
      x <- 42
      escreval("Ola ", x)
   fimalgoritmo

.. code:: postgresql

   -- a comment
   SELECT name, age::text FROM people WHERE tags @> ARRAY['admin'];

.. code:: psql

   db=# SELECT 1 AS one; -- a comment
    one
   -----
      1
   (1 row)

.. code:: psysh

   >>> $x = [1, 2, 3]; // a comment
   => [1, 2, 3]

.. code:: pug

   //- a comment
   ul#list
     each item in items
       li= item

.. code:: pwsh-session

   PS C:\> Get-ChildItem -Name # a comment
   file.txt

.. code:: rbcon

   irb(main):001:0> [1, 2, 3].sum # a comment
   => 6

.. code:: rconsole

   > x <- c(1, 2, 3) # a comment
   > mean(x)
   [1] 2

.. code:: rebol

   REBOL [Title: "Hello"] ; a comment
   print "Hello"

.. code:: red

   Red [Title: "Hello"] ; a comment
   print "Hello"

.. code:: robotframework

   *** Test Cases ***
   Greeting    # a comment
       Log    Hello, World

.. code:: sass

   // a comment
   $color: #333
   body
     color: $color

.. code:: scaml

   -# a comment
   %p= "Hello " + name

.. code:: slash

   <% # a comment
   print("Hello");
   %>

.. code:: slim

   / a comment
   p.greeting Hello #{name}
   ul
     - items.each do |item|
       li = item

.. code:: smarty

   {* a comment *}
   {foreach $items as $item}<li>{$item}</li>{/foreach}

.. code:: sml

   (* a comment *)
   fun fact 0 = 1
     | fact n = n * fact (n - 1)

.. code:: snowball

   // a comment
   define stem as (
     [substring] among ('ing' (delete))
   )

.. code:: sqlite3

   sqlite> SELECT 1 + 1; -- a comment
   2

.. code:: ssp

   <%@ val name: String %>
   <p>Hello ${name}</p> <%-- a comment --%>

.. code:: tcshcon

   % echo $HOME # a comment
   /home/alice

.. code:: tea

   <% template greet(String name) %> <%-- a comment --%>
   Hello <% name %>

.. code:: terraform

   # a comment
   resource "aws_instance" "web" {
     ami           = "ami-12345"
     instance_type = "t2.micro"
   }

.. code:: tid

   title: Hello
   tags: greeting

   ! A heading
   Some ''bold'' text and a [[link]].

.. code:: tnt

   [ a comment ]
   1 Aa:~Sa=0 axiom 1
   2 ~S0=0 specification (line 1)

.. code:: treetop

   # a comment
   grammar Greeting
     rule hello
       'hello' space name
     end
   end

.. code:: urbiscript

   // a comment
   var x = 42;
   echo("Hello " + x);

.. code:: wikitext

   == A heading ==
   <!-- a comment -->
   Some '''bold''' text and a [[link]].

.. code:: xml+cheetah

   <greeting>$name</greeting> ## a comment

.. code:: xml+smarty

   <greeting>{$name}</greeting> {* a comment *}

.. code:: xpp

   // a comment
   static void main(Args _args)
   {
       info("Hello");
   }

.. code:: xquery

   (: a comment :)
   for $x in (1, 2, 3)
   return <item>{$x * 2}</item>

Inline code in a language: :code:`plain`, and with a role:

.. role:: py(code)
   :language: python

:py:`print(len([1, 2]))`
