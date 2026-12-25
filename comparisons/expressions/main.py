"""Works out a sum, and shows it as text."""

from dataclasses import dataclass


@dataclass
class Number:
    n: int


@dataclass
class Add:
    a: "Expr"
    b: "Expr"


@dataclass
class Times:
    a: "Expr"
    b: "Expr"


@dataclass
class Minus:
    a: "Expr"


type Expr = Number | Add | Times | Minus


def value(expr: Expr) -> int:
    match expr:
        case Number(n):
            return n
        case Add(a, b):
            return value(a) + value(b)
        case Times(a, b):
            return value(a) * value(b)
        case Minus(a):
            return -value(a)


def show(expr: Expr) -> str:
    match expr:
        case Number(n):
            return str(n)
        case Add(a, b):
            return f"({show(a)} + {show(b)})"
        case Times(a, b):
            return f"{show(a)} * {show(b)}"
        case Minus(a):
            return f"-{show(a)}"


expr = Times(Add(Number(2), Number(5)), Minus(Number(6)))
print(f"{show(expr)} = {value(expr)}")
