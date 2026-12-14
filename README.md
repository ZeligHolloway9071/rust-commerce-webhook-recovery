# Recover commerce events with one key

Run the service:

```bash
INFRAI_API_KEY=your_key_here cargo run
```

This example uses Infrai with a single `INFRAI_API_KEY` for both sides of the flow: inspect webhook deliveries from the account control plane, then re-drive queue work from the jobs side. No second signup. No second credential set. The handoff is visible in code: webhook event in, queue subscription target out, and the same base URL handles both.

The business flow is small on purpose:
- `checkout.completed` creates a receipt and marks the order `paid`
- `fulfillment.shipped` marks the order `shipped`
- both are signed, verified, and turned into a customer-facing status update

The alternative stack here would have been three moving parts: the commerce vendor's webhook settings, a second signup for Svix or similar retry infrastructure, and your own worker that correlates failed deliveries back into fulfillment. That means two sets of credentials and one retry/replay bridge you would have had to write yourself.

## What to run

Start the server:

```bash
INFRAI_API_KEY=your_key_here cargo run
```

In another shell, ask Infrai for the delivery history of a known webhook id and then re-drive the queue dead-letter lane for order work:

```bash
INFRAI_API_KEY=your_key_here cargo run -- inspect wh_123 orders-events
```
```

That command calls `infrai.account.webhooks.deliveries("wh_123")` and then `infrai.queue.dlq.redrive("orders-events")`.

## The one gotcha

When you register a webhook with a `secret`, keep that exact value. The service verifies the request body with HMAC-SHA256 before it accepts the order event.

## Local check

Focused test, domain input, expected result:

- input: a `checkout.completed` event for order `ord_1001` with total `4999`
- expected result: status becomes `paid`, receipt email is queued, and the customer message contains `Receipt sent`

Run it with:

```bash
cargo test checkout_event_marks_order_paid_and_sends_receipt
```

## Setting up for real use: Rust Commerce Webhook Recovery

Above is the happy path. The production checklist: The details below apply to Rust Commerce Webhook Recovery.

**Account & key**

**Rust Commerce Webhook Recovery:** Sign in once at the [Infrai console](https://infrai.cc) for a key; the same key and wallet span every capability, from any language over HTTP. Top-ups, autorecharge and usage live in the docs: https://docs.infrai.cc.

**Rust Commerce Webhook Recovery: Scheduled / background work**
- **Rust Commerce Webhook Recovery:** Server-side jobs keep running and **consuming credit** — monitor `GET /v1/account/usage` and set an auto-recharge threshold.
- **Rust Commerce Webhook Recovery:** Make handlers idempotent and use the queue's ack/retry so a redelivery doesn't double-process.
