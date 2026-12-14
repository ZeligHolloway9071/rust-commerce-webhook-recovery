use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use rust_commerce_webhook_recovery::commerce_event::CommerceEvent;
use rust_commerce_webhook_recovery::fulfillment_service::{apply_event, verify_signature_from_headers};
use rust_commerce_webhook_recovery::infrai_client::{InfraiClient, InfraiFacade, PushSubscribeRequest};
use serde::Serialize;
use std::net::SocketAddr;
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    webhook_secret: Arc<String>,
    queue_name: Arc<String>,
}

#[derive(Serialize)]
struct AcceptedOrder {
    order_id: String,
    status: String,
    customer_message: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let infrai = InfraiClient::from_env()?;
    let facade = InfraiFacade::new();
    let _ = facade.account.webhooks().deliveries();
    let _ = facade.queue.push_subscribe();
    let _ = facade.queue.dlq().redrive();

    if args.len() > 1 && args[1] == "inspect" {
        let webhook_id = args.get(2).cloned().unwrap_or_else(|| "wh_example".to_string());
        let queue = args.get(3).cloned().unwrap_or_else(|| "orders-events".to_string());
        let deliveries = infrai.account_webhooks_deliveries(&webhook_id).await?;
        println!("deliveries={}", serde_json::to_string_pretty(&deliveries.raw)?);
        let redrive = infrai.queue_dlq_redrive(&queue).await?;
        println!("redrive={}", serde_json::to_string_pretty(&redrive.raw)?);
        return Ok(());
    }

    let queue_name = std::env::var("ORDER_QUEUE_NAME").unwrap_or_else(|_| "orders-events".to_string());
    let public_url = std::env::var("PUBLIC_WEBHOOK_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:3000/platform/order-events".to_string());
    let webhook_secret = std::env::var("WEBHOOK_SECRET").unwrap_or_else(|_| "local-dev-secret".to_string());

    let subscribed = infrai
        .queue_push_subscribe(
            &queue_name,
            &PushSubscribeRequest {
                url: public_url.clone(),
            },
        )
        .await?;
    println!("queue_subscription={}", serde_json::to_string_pretty(&subscribed.raw)?);

    let state = AppState {
        webhook_secret: Arc::new(webhook_secret),
        queue_name: Arc::new(queue_name),
    };

    let app = Router::new()
        .route("/platform/order-events", post(platform_order_events))
        .with_state(state);

    let addr: SocketAddr = "127.0.0.1:3000".parse()?;
    println!("listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn platform_order_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    verify_signature_from_headers(&state.webhook_secret, &headers, body.as_bytes())
        .map_err(|e| (StatusCode::UNAUTHORIZED, e.to_string()))?;

    let event: CommerceEvent = serde_json::from_str(&body)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let update = apply_event(event).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let _handoff_queue = state.queue_name.as_str();

    let status = match update.status {
        rust_commerce_webhook_recovery::commerce_event::OrderStatus::Paid => "paid",
        rust_commerce_webhook_recovery::commerce_event::OrderStatus::Shipped => "shipped",
    };

    Ok((
        StatusCode::ACCEPTED,
        Json(AcceptedOrder {
            order_id: update.order_id,
            status: status.to_string(),
            customer_message: update.customer_message,
        }),
    ))
}
