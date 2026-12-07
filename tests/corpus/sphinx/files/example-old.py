# A module.
import os
import sys


class Greeter:
	"""Greets."""

    def greet(self, name):
        return "Hello, " + name


def main():
    print(Greeter().greet("world"))
