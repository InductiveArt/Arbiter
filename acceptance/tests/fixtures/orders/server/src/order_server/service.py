from typing import override

from connectrpc.code import Code
from connectrpc.errors import ConnectError
from connectrpc.request import RequestContext

from order_server.gen.orders.v1.orders_connect import OrderService
from order_server.gen.orders.v1.orders_pb import CreateOrderRequest
from order_server.gen.orders.v1.orders_pb import CreateOrderResponse
from order_server.gen.orders.v1.orders_pb import GetOrderRequest
from order_server.gen.orders.v1.orders_pb import GetOrderResponse
from order_server.gen.orders.v1.orders_pb import Order
from order_server.gen.orders.v1.orders_pb import OrderLine
from order_server.gen.orders.v1.orders_pb import OrderStatus
from order_server.orders import EmptyOrderError
from order_server.orders import Line
from order_server.orders import OrderBook
from order_server.orders import PlacedOrder
from order_server.orders import Status

_STATUS = {
    Status.OPEN: OrderStatus.OPEN,
    Status.SHIPPED: OrderStatus.SHIPPED,
}


class OrderBookService(OrderService):
    """Answers the contract's calls from an order book."""

    def __init__(self, book: OrderBook) -> None:
        self._book = book

    @override
    async def get_order(
        self, request: GetOrderRequest, ctx: RequestContext[GetOrderRequest, GetOrderResponse], /
    ) -> GetOrderResponse:
        order = self._book.find(request.id)
        if order is None:
            raise ConnectError(Code.NOT_FOUND, f"no order {request.id}")
        return GetOrderResponse(order=_told(order))

    @override
    async def create_order(
        self,
        request: CreateOrderRequest,
        ctx: RequestContext[CreateOrderRequest, CreateOrderResponse],
        /,
    ) -> CreateOrderResponse:
        lines = [
            Line(sku=line.sku, quantity=line.quantity, unit_price_cents=line.unit_price_cents)
            for line in request.lines
        ]
        try:
            order = self._book.place(request.customer, lines)
        except EmptyOrderError as empty:
            raise ConnectError(Code.INVALID_ARGUMENT, "an order needs a line") from empty
        return CreateOrderResponse(order=_told(order))


def _told(order: PlacedOrder) -> Order:
    return Order(
        id=order.id,
        customer=order.customer,
        status=_STATUS[order.status],
        lines=[
            OrderLine(sku=line.sku, quantity=line.quantity, unit_price_cents=line.unit_price_cents)
            for line in order.lines
        ],
        total_cents=order.total_cents,
    )
