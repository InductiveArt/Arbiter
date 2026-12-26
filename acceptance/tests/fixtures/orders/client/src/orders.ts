import type { MessageInitShape } from "@bufbuild/protobuf";
import type { Client } from "@connectrpc/connect";
import { Code } from "@connectrpc/connect";
import { ConnectError } from "@connectrpc/connect";
import { createClient } from "@connectrpc/connect";
import type { Transport } from "@connectrpc/connect";
import type { CreateOrderRequestSchema } from "./gen/orders/v1/orders_pb.js";
import type { Order } from "./gen/orders/v1/orders_pb.js";
import { OrderService } from "./gen/orders/v1/orders_pb.js";

export class Orders {
  readonly #client: Client<typeof OrderService>;

  constructor(transport: Transport) {
    this.#client = createClient(OrderService, transport);
  }

  async place(order: MessageInitShape<typeof CreateOrderRequestSchema>): Promise<Order> {
    const { order: placed } = await this.#client.createOrder(order);
    if (placed === undefined) {
      throw new ConnectError("the service told no order", Code.DataLoss);
    }
    return placed;
  }

  /** The order of that id, or nothing when no order has it. */
  async find(id: string): Promise<Order | undefined> {
    try {
      const { order } = await this.#client.getOrder({ id });
      return order;
    } catch (failure) {
      if (failure instanceof ConnectError && failure.code === Code.NotFound) {
        return undefined;
      }
      throw failure;
    }
  }
}
