use crate::commerce_event::{CommerceEvent, CommerceEventType, OrderStatus, OrderUpdate};
use axum::http::HeaderMap;
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub type HmacSha256 = Hmac<Sha256>;

#[derive(Debug)]
pub enum ServiceError {
    MissingSignature,
    InvalidSignature,
    InvalidHeader,
    Serialize(serde_json::Error),
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServiceError::MissingSignature => write!(f, "missing signature"),
            ServiceError::InvalidSignature => write!(f, "invalid signature"),
            ServiceError::InvalidHeader => write!(f, "invalid header"),
            ServiceError::Serialize(e) => write!(f, "serialize error: {e}"),
        }
    }
}

impl std::error::Error for ServiceError {}

pub fn verify_signature(secret: &str, payload: &[u8], signature_hex: &str) -> Result<(), ServiceError> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).map_err(|_| ServiceError::InvalidSignature)?;
    mac.update(payload);
    let expected = mac.finalize().into_bytes();
    let provided = hex::decode(signature_hex).map_err(|_| ServiceError::InvalidHeader)?;
    if expected.as_slice() == provided.as_slice() {
        Ok(())
    } else {
        Err(ServiceError::InvalidSignature)
    }
}

pub fn verify_signature_from_headers(secret: &str, headers: &HeaderMap, payload: &[u8]) -> Result<(), ServiceError> {
    let signature = headers
        .get("x-webhook-signature")
        .ok_or(ServiceError::MissingSignature)?
        .to_str()
        .map_err(|_| ServiceError::InvalidHeader)?;
    verify_signature(secret, payload, signature)
}

pub fn apply_event(event: CommerceEvent) -> Result<OrderUpdate, ServiceError> {
    let update = match event.event_type {
        CommerceEventType::CheckoutCompleted => OrderUpdate {
            order_id: event.order_id.clone(),
            status: OrderStatus::Paid,
            customer_message: format!("Receipt sent to {}", event.customer_email),
            queue_payload: serde_json::to_string(&serde_json::json!({
                "kind": "send_receipt",
                "order_id": event.order_id,
                "customer_email": event.customer_email,
                "total_cents": event.total_cents
            }))
            .map_err(ServiceError::Serialize)?,
        },
        CommerceEventType::FulfillmentShipped => OrderUpdate {
            order_id: event.order_id.clone(),
            status: OrderStatus::Shipped,
            customer_message: format!(
                "Order shipped{}",
                event
                    .tracking_number
                    .as_ref()
                    .map(|t| format!(" with tracking {t}"))
                    .unwrap_or_default()
            ),
            queue_payload: serde_json::to_string(&serde_json::json!({
                "kind": "notify_shipped",
                "order_id": event.order_id,
                "customer_email": event.customer_email,
                "tracking_number": event.tracking_number
            }))
            .map_err(ServiceError::Serialize)?,
        },
    };
    Ok(update)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commerce_event::{CommerceEvent, CommerceEventType, OrderStatus};

    #[test]
    fn checkout_event_marks_order_paid_and_sends_receipt() {
        let event = CommerceEvent {
            event_type: CommerceEventType::CheckoutCompleted,
            order_id: "ord_1001".to_string(),
            customer_email: "buyer@example.com".to_string(),
            total_cents: 4999,
            tracking_number: None,
        };

        let result = apply_event(event).unwrap();

        assert_eq!(result.order_id, "ord_1001");
        assert_eq!(result.status, OrderStatus::Paid);
        assert!(result.customer_message.contains("Receipt sent"));
        assert!(result.queue_payload.contains("send_receipt"));
    }
}
