import { Code } from "@connectrpc/connect";
import { ConnectError } from "@connectrpc/connect";
import { createRouterTransport } from "@connectrpc/connect";
import { expect } from "vitest";
import { test } from "vitest";
import { OrderService } from "../src/gen/orders/v1/orders_pb.js";
import { OrderStatus } from "../src/gen/orders/v1/orders_pb.js";
import { Orders } from "../src/orders.js";

function answering(code?: Code): Orders {
  return new Orders(
    createRouterTransport(({ service }) => {
      service(OrderService, {
        createOrder: ({ customer, lines }) => ({
          order: { id: "order-1", customer, lines, status: OrderStatus.OPEN },
        }),
        getOrder: ({ id }) => {
          if (code !== undefined) {
            throw new ConnectError(`no order ${id}`, code);
          }
          return { order: { id } };
        },
      });
    }),
  );
}

test("a placed order comes back as the service told it", async () => {
  const placed = await answering().place({
    customer: "Ada",
    lines: [{ sku: "tea", quantity: 2, unitPriceCents: 450n }],
  });

  expect(placed.id).toBe("order-1");
  expect(placed.customer).toBe("Ada");
  expect(placed.lines.map((line) => line.sku)).toEqual(["tea"]);
});

test("an order that exists is found by its id", async () => {
  const found = await answering().find("order-7");

  expect(found?.id).toBe("order-7");
});

test("an order nobody placed is nothing, not a failure", async () => {
  await expect(answering(Code.NotFound).find("order-9")).resolves.toBeUndefined();
});

test("any other refusal reaches the caller", async () => {
  await expect(answering(Code.PermissionDenied).find("order-9")).rejects.toThrow("no order");
});
