# Equations, diagrams and mentions

As saved by the editor.

$$
\frac{a}{b} + c^2 + 1
$$

Energy $E=mc^2$ rocks

[example.org](https://example.org/page "stilla:bookmark")

```plot
title: Waves
x: -2pi..2pi
a = 2.5 in 0..3
f(x) = a sin(x)
g(x) = cos(2x) / 2
points: (0, 0) "origin"
```

```chart
type: bar
title: Revenue by quarter
labels: Q1, Q2, Q3, Q4
2025: 12, 18, 15, 22
2026: 16, 21, 24, 30
```

```usecase
system: Online shop
actor Customer
actor Admin
Customer -> Browse catalog
Customer -> Check out
Check out ..> Pay : include
Track order ..> Check out : extend
Customer -> Track order
Admin -> Manage products
```

```mermaid
classDiagram
    class Order {
        +UUID id
        +Date placedAt
        +total() Money
    }
    class Customer {
        +String name
        +String email
    }
    class LineItem {
        +int quantity
        +Money price
    }
    class Shape {
        <<interface>>
        +area() double
    }
    Customer "1" --> "*" Order : places
    Order *-- "1..*" LineItem
    Shape <|.. Circle
    Shape <|.. Square
```

Due [15 Nov 2026](date:2026-11-15)  cc [@ana](mention:00000000-0000-4000-8000-000000000001)

Written in the source view.
