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

.. code:: agda

   data Nat : Set where
     zero : Nat
     suc  : Nat -> Nat -- a comment

.. code:: ng2

   <li *ngFor="let item of items" [class.active]="item.on" (click)="pick(item)">{{ item.name }}</li>

.. code:: antlr

   grammar Expr;
   expr : expr ('*'|'/') expr | INT ;
   INT  : [0-9]+ ; // a comment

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

.. code:: antlr-python

   grammar T;
   options { language = Python3; }
   start : ID { print($ID.text) } ;

.. code:: apacheconf

   <VirtualHost *:80>
       ServerName example.org
       DocumentRoot "/var/www/html" # a comment
   </VirtualHost>

.. code:: applescript

   tell application "Finder"
       set n to count of windows -- a comment
   end tell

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

.. code:: batch

   @echo off
   set COUNT=42
   if "%1"=="" (echo Hello %COUNT%) else goto :end
   rem a comment

.. code:: bbcode

   [b]Bold[/b] and [url=https://example.org]a link[/url]

.. code:: bitbake

   SUMMARY = "An example"
   SRC_URI = "git://example.org/repo.git;branch=main"
   do_install() {
       install -d ${D}${bindir}
   }

.. code:: bnf

   <expr> ::= <term> | <expr> "+" <term>

.. code:: c-objdump

   0000000000001139 <main>:
       1139:       55                      push   %rbp
       113a:       48 89 e5                mov    %rsp,%rbp

.. code:: caddyfile

   example.org {
           reverse_proxy localhost:8080
           encode gzip # a comment
   }

.. code:: capnp

   @0xbf5147cbbecf40c1;
   struct Person {
     name @0 :Text;
     age  @1 :UInt8 = 42; # a comment
   }

.. code:: cfengine3

   bundle agent main
   {
     reports:
         "Hello, $(sys.host)"; # a comment
   }

.. code:: chapel

   proc twice(x: int): int { return x * 2; }
   writeln("Hello ", twice(21)); // a comment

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

.. code:: cpp-objdump

   0000000000001149 <_Z5twicei>:
       1149:       f3 0f 1e fa             endbr64
       114d:       8d 04 3f                lea    (%rdi,%rdi,1),%eax

.. code:: css+mako

   p { color: ${color}; margin: 0 1.5em; }

.. code:: css+php

   p { color: <?php echo $color; ?>; }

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

.. code:: dtd

   <!ELEMENT note (to, body)>
   <!ATTLIST note id ID #REQUIRED>
   <!-- a comment -->

.. code:: ebnf

   digit = "0" | "1" | "2" ;
   number = digit, { digit } ; (* a comment *)

.. code:: eiffel

   class HELLO create make feature
     make do print ("Hello%N") end -- a comment
   end

.. code:: elm

   main : Html msg
   main = text ("Hello " ++ String.fromInt 42) -- a comment

.. code:: erlang

   -module(hello).
   -export([greet/1]).
   greet(Name) -> io:format("Hello, ~s~n", [Name]). % a comment

.. code:: fsharp

   let twice x = x * 2 // a comment
   printfn "Hello %d" (twice 21)

.. code:: factor

   USING: io math ;
   "Hello" print 21 2 * . ! a comment

.. code:: fennel

   (fn greet [name] (print (.. "Hello, " name))) ; a comment
   (greet :world)

.. code:: fish

   function greet --argument name
       echo "Hello, $name" # a comment
   end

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

.. code:: gcode

   G21 ; millimetres
   G1 X10.5 Y20 F1500
   M104 S200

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

.. code:: googlesql

   SELECT name, COUNT(*) AS n FROM `project.dataset.table`
   WHERE id > 42 GROUP BY name; -- a comment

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

.. code:: html+ng2

   <ul><li *ngFor="let i of items">{{ i | uppercase }}</li></ul>

.. code:: html+mako

   <ul>% for i in items:
   <li>${i}</li>
   % endfor
   </ul>

.. code:: html+php

   <p>Hello, <?php echo htmlspecialchars($name); ?>!</p>

.. code:: html+twig

   <ul>{% for i in items %}<li>{{ i|upper }}</li>{% endfor %}</ul>

.. code:: html+velocity

   <ul>#foreach( $i in $items )<li>$i</li>#end</ul>

.. code:: hylang

   (defn greet [name] (print (+ "Hello, " name))) ; a comment

.. code:: idris

   module Main
   main : IO ()
   main = putStrLn "Hello" -- a comment

.. code:: irc

   [12:01] <ada> Hello, world
   [12:02] * bob waves

.. code:: isabelle

   theory Hello imports Main begin
   lemma "x + 0 = (x::nat)" by simp (* a comment *)
   end

.. code:: janet

   (defn greet [name] (print "Hello, " name)) # a comment

.. code:: javascript+mako

   var items = ${items | h};

.. code:: javascript+php

   var name = "<?php echo $name; ?>";

.. code:: jmespath

   locations[?state == 'WA'].name | sort(@) | {names: join(', ', @)}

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

.. code:: k

   f:{x*2} / a comment
   f 1 2 3

.. code:: kconfig

   config EXAMPLE
           bool "Example feature"
           default y
           help
             An example.

.. code:: kmsg

   [    0.000000] Linux version 6.12.0 (gcc 14.2.0)
   [    1.234567] usb 1-1: new high-speed USB device number 2

.. code:: kql

   StormEvents
   | where State == "TEXAS" and DamageProperty > 0
   | summarize count() by EventType // a comment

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

.. code:: mako

   <%inherit file="base.html"/>
   % for i in items:
   ${i}
   % endfor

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

.. code:: meson

   project('hello', 'c', version : '1.0')
   executable('hello', 'main.c') # a comment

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

.. code:: mxml

   <?xml version="1.0"?>
   <s:Application xmlns:s="library://ns.adobe.com/flex/spark">
     <fx:Script><![CDATA[ var n:int = 42; ]]></fx:Script>
   </s:Application>

.. code:: mysql

   SELECT `name`, COUNT(*) AS n FROM users
   WHERE id > 42 GROUP BY `name`; # a comment

.. code:: nasm

   section .text
   global _start
   _start: mov eax, 42 ; a comment
           ret

.. code:: nginx

   server {
       listen 80;
       location / { proxy_pass http://127.0.0.1:8080; } # a comment
   }

.. code:: nimrod

   proc twice(x: int): int = x * 2 # a comment
   echo "Hello ", twice(21)

.. code:: nixos

   { pkgs ? import <nixpkgs> {} }:
   pkgs.mkShell { buildInputs = [ pkgs.cargo ]; } # a comment

.. code:: nsis

   Name "Example"
   Section "Install"
     SetOutPath $INSTDIR ; a comment
   SectionEnd

.. code:: objdump

   0000000000001139 <main>:
       1139:       55                      push   %rbp
       113a:       c3                      ret

.. code:: objdump-nasm

   00000000  B82A000000        mov eax,0x2a
   00000005  C3                ret

.. code:: ocaml

   let twice x = x * 2 (* a comment *)
   let () = Printf.printf "Hello %d\n" (twice 21)

.. code:: octave

   function y = twice(x)
     y = x * 2; % a comment
   end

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

.. code:: peg

   Expr <- Term ('+' Term)*
   Term <- [0-9]+  # a comment

.. code:: perl

   use strict;
   my @names = qw(a b);
   print "Hello, $names[0]\n" if $#names > 0; # a comment

.. code:: pkgconfig

   prefix=/usr
   libdir=${prefix}/lib
   Name: rstx
   Libs: -L${libdir} -lrstx

.. code:: postscript

   %!PS
   /Helvetica findfont 12 scalefont setfont
   72 720 moveto (Hello) show showpage

.. code:: powershell

   $count = 42 # a comment
   Get-ChildItem -Path . | Where-Object { $_.Length -gt $count }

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

.. code:: python2

   print "Hello", 42L  # a comment
   exec "x = 1"

.. code:: py2tb

   Traceback (most recent call last):
     File "example.py", line 1, in <module>
       print 1/0
   ZeroDivisionError: integer division or modulo by zero

.. code:: q

   f:{x*2} / a comment
   f til 5

.. code:: qbasic

   DIM count AS INTEGER
   count = 42 ' a comment
   PRINT "Hello"; count

.. code:: racket

   #lang racket
   (define (twice x) (* x 2)) ; a comment
   (displayln (twice 21))

.. code:: rd

   \name{twice}
   \title{Twice a Number}
   \usage{twice(x)} % a comment

.. code:: reasonml

   let twice = x => x * 2; /* a comment */
   Js.log("Hello " ++ string_of_int(twice(21)));

.. code:: registry

   Windows Registry Editor Version 5.00

   [HKEY_CURRENT_USER\Software\Example]
   "Count"=dword:0000002a

.. code:: rego

   package example
   default allow := false
   allow if input.user == "admin" # a comment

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

.. code:: splus

   twice <- function(x) x * 2 # a comment
   print(twice(c(1, 2, 3)))

.. code:: sas

   data work.example;
     set sashelp.class;
     bmi = weight / height**2; /* a comment */
   run;

.. code:: scala

   object Main extends App {
     val names = List("a", "b")
     println(s"Hello ${names.size}") // a comment
   }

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

.. code:: sieve

   require "fileinto";
   if header :contains "subject" "rstx" { fileinto "rstx"; } # a comment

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

.. code:: smithy

   namespace example.weather
   service Weather { version: "2006-03-01" } // a comment

.. code:: solidity

   pragma solidity ^0.8.0;
   contract Counter { uint256 public count = 42; } // a comment

.. code:: sparql

   PREFIX foaf: <http://xmlns.com/foaf/0.1/>
   SELECT ?name WHERE { ?p foaf:name ?name } LIMIT 10 # a comment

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

.. code:: thrift

   namespace py example
   struct Person { 1: required string name, 2: optional i32 age = 42 } // a comment

.. code:: todotxt

   (A) 2026-12-11 Release rstx +rstx @work due:2026-12-12
   x 2026-12-10 Release rubricator +rubricator

.. code:: tsql

   DECLARE @count INT = 42; -- a comment
   SELECT TOP 10 [name] FROM dbo.users WHERE id > @count;

.. code:: tsx

   const App = ({ name }: { name: string }) => <p>Hello, {name}</p>; // a comment

.. code:: twig

   {% for item in items %}{{ item.name|upper }}{% endfor %}{# a comment #}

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

.. code:: velocity

   #foreach( $i in $items )$i.name#end ## a comment

.. code:: verilog

   module counter(input clk, output reg [7:0] q);
     always @(posedge clk) q <= q + 8'd1; // a comment
   endmodule

.. code:: vhdl

   entity counter is
     port (clk : in std_logic; q : out unsigned(7 downto 0)); -- a comment
   end entity;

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

.. code:: xml+php

   <items><?php foreach ($items as $i) { echo "<item>$i</item>"; } ?></items>

.. code:: xorg.conf

   Section "Device"
       Identifier "Card0"
       Driver     "amdgpu" # a comment
   EndSection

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

.. code:: zone

   $ORIGIN example.org.
   @   3600 IN SOA ns1 admin 1 7200 3600 1209600 3600
   www      IN A   192.0.2.1 ; a comment

Inline code in a language: :code:`plain`, and with a role:

.. role:: py(code)
   :language: python

:py:`print(len([1, 2]))`
