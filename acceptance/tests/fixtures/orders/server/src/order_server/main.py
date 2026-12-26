from argparse import ArgumentParser

import uvicorn

from order_server.app import order_app


def main() -> None:
    parser = ArgumentParser(prog="order-server")
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--allow-origin", action="append", default=[])
    given = parser.parse_args()
    uvicorn.run(order_app(given.allow_origin), host="127.0.0.1", port=given.port)
