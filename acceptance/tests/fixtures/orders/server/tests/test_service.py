import asyncio
from collections.abc import Awaitable
from collections.abc import Callable

import pytest
from connectrpc.code import Code
from connectrpc.errors import ConnectError
from pyqwest import Client
from pyqwest.testing import ASGITransport

from order_server.app import order_app
from order_server.gen.orders.v1.orders_connect import OrderServiceClient
from order_server.gen.orders.v1.orders_pb import CreateOrderRequest
from order_server.gen.orders.v1.orders_pb import GetOrderRequest
from order_server.gen.orders.v1.orders_pb import Order
from order_server.gen.orders.v1.orders_pb import OrderLine
from order_server.gen.orders.v1.orders_pb import OrderStatus


def called[Answer](ask: Callable[[OrderServiceClient], Awaitable[Answer]]) -> Answer:
    async def run() -> Answer:
        transport = ASGITransport(order_app([]))
        async with OrderServiceClient("http://orders", http_client=Client(transport)) as client:
            return await ask(client)

    return asyncio.run(run())


def test_a_created_order_is_told_back_with_its_lines_and_its_total() -> None:
    async def ask(client: OrderServiceClient) -> Order | None:
        lines = [
            OrderLine(sku="tea", quantity=2, unit_price_cents=450),
            OrderLine(sku="cup", quantity=1, unit_price_cents=1200),
        ]
        created = await client.create_order(CreateOrderRequest(customer="Ada", lines=lines))
        assert created.order is not None
        told = await client.get_order(GetOrderRequest(id=created.order.id))
        return told.order

    order = called(ask)

    assert order is not None
    assert order.customer == "Ada"
    assert order.status == OrderStatus.OPEN
    assert [line.sku for line in order.lines] == ["tea", "cup"]
    assert order.total_cents == 2100


def test_an_order_nobody_placed_is_not_found() -> None:
    with pytest.raises(ConnectError) as raised:
        called(lambda client: client.get_order(GetOrderRequest(id="order-9")))

    assert raised.value.code == Code.NOT_FOUND


def test_an_order_with_no_line_is_refused() -> None:
    with pytest.raises(ConnectError) as raised:
        called(lambda client: client.create_order(CreateOrderRequest(customer="Ada")))

    assert raised.value.code == Code.INVALID_ARGUMENT
