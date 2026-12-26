import { createConnectTransport } from "@connectrpc/connect-web";
import type { Order } from "./gen/orders/v1/orders_pb.js";
import { OrderStatusSchema } from "./gen/orders/v1/orders_pb.js";
import { Orders } from "./orders.js";

function told(order: Order): string {
  const lines = order.lines.map((line) => `${line.quantity} x ${line.sku}`).join(", ");
  const status = OrderStatusSchema.value[order.status]?.localName ?? "unknown";
  return `${order.id} for ${order.customer}: ${lines}, ${order.totalCents} cents, ${status}`;
}

const baseUrl = process.argv[2] ?? "http://127.0.0.1:8080";
const orders = new Orders(createConnectTransport({ baseUrl }));

const placed = await orders.place({
  customer: "Ada",
  lines: [
    { sku: "tea", quantity: 2, unitPriceCents: 450n },
    { sku: "cup", quantity: 1, unitPriceCents: 1200n },
  ],
});
console.log(`placed  ${told(placed)}`);

const found = await orders.find(placed.id);
console.log(`found   ${found === undefined ? "nothing" : told(found)}`);

const missing = await orders.find("order-404");
console.log(`missing ${missing === undefined ? "nothing" : told(missing)}`);
