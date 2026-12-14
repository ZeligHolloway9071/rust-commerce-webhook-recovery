use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CommerceEventType {
    CheckoutCompleted,
    FulfillmentShipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommerceEvent {
    pub event_type: CommerceEventType,
    pub order_id: String,
    pub customer_email: String,
    pub total_cents: u64,
    pub tracking_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderStatus {
    Paid,
    Shipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderUpdate {
    pub order_id: String,
    pub status: OrderStatus,
    pub customer_message: String,
    pub queue_payload: String,
}
