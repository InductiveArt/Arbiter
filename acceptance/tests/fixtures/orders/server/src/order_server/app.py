from starlette.middleware.cors import CORSMiddleware

from order_server.gen.orders.v1.orders_connect import OrderServiceASGIApplication
from order_server.orders import OrderBook
from order_server.service import OrderBookService


def order_app(allowed_origins: list[str]) -> CORSMiddleware:
    """The order service, callable by a browser on one of the origins given."""
    return CORSMiddleware(
        OrderServiceASGIApplication(OrderBookService(OrderBook())),
        allow_origins=allowed_origins,
        allow_methods=["GET", "POST"],
        allow_headers=[
            "content-type",
            "connect-protocol-version",
            "connect-timeout-ms",
            "x-user-agent",
        ],
    )
