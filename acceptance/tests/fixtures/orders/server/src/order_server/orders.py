from collections.abc import Sequence
from dataclasses import dataclass
from enum import Enum


class Status(Enum):
    OPEN = "open"
    SHIPPED = "shipped"


@dataclass(frozen=True)
class Line:
    sku: str
    quantity: int
    unit_price_cents: int


@dataclass(frozen=True)
class PlacedOrder:
    id: str
    customer: str
    status: Status
    lines: tuple[Line, ...]

    @property
    def total_cents(self) -> int:
        return sum(line.quantity * line.unit_price_cents for line in self.lines)


class EmptyOrderError(Exception):
    """An order was placed with no line."""


class OrderBook:
    """Every order placed since the process started, by its id."""

    def __init__(self) -> None:
        self._orders: dict[str, PlacedOrder] = {}

    def place(self, customer: str, lines: Sequence[Line]) -> PlacedOrder:
        if not lines:
            raise EmptyOrderError
        order = PlacedOrder(
            id=f"order-{len(self._orders) + 1}",
            customer=customer,
            status=Status.OPEN,
            lines=tuple(lines),
        )
        self._orders[order.id] = order
        return order

    def find(self, order_id: str) -> PlacedOrder | None:
        return self._orders.get(order_id)
