use reqwest::{Client, Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct Envelope<T> {
    pub ok: bool,
    pub data: Option<T>,
    pub error: Option<InfraiApiErrorBody>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InfraiApiErrorBody {
    pub code: String,
    pub message: Option<String>,
}

#[derive(Debug)]
pub enum InfraiError {
    MissingApiKey,
    Http(reqwest::Error),
    Decode(reqwest::Error),
    Api {
        status: StatusCode,
        code: String,
        message: Option<String>,
    },
    MissingData,
}

impl std::fmt::Display for InfraiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InfraiError::MissingApiKey => write!(f, "INFRAI_API_KEY is not set"),
            InfraiError::Http(e) => write!(f, "http error: {e}"),
            InfraiError::Decode(e) => write!(f, "decode error: {e}"),
            InfraiError::Api { status, code, message } => {
                write!(f, "api error {} {}", status, code)?;
                if let Some(message) = message {
                    write!(f, ": {message}")?;
                }
                Ok(())
            }
            InfraiError::MissingData => write!(f, "missing data"),
        }
    }
}

impl std::error::Error for InfraiError {}

#[derive(Clone)]
pub struct InfraiClient {
    base_url: String,
    api_key: String,
    http: Client,
}

#[derive(Debug, Deserialize)]
pub struct WebhookDeliveries {
    #[serde(flatten)]
    pub raw: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct PushSubscribeResponse {
    #[serde(flatten)]
    pub raw: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct RedriveResponse {
    #[serde(flatten)]
    pub raw: serde_json::Value,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, InfraiError> {
        let api_key = std::env::var("INFRAI_API_KEY").map_err(|_| InfraiError::MissingApiKey)?;
        Ok(Self {
            base_url: "https://api.infrai.cc".to_string(),
            api_key,
            http: Client::new(),
        })
    }

    async fn send<T, B>(&self, method: Method, path: &str, body: Option<&B>) -> Result<T, InfraiError>
    where
        T: DeserializeOwned,
        B: Serialize + ?Sized,
    {
        let url = format!("{}{}", self.base_url, path);
        let mut attempt = 0u32;
        let mut backoff = Duration::from_millis(200);

        loop {
            let mut req = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(&self.api_key);
            if let Some(body) = body {
                req = req.json(body);
            }

            let response = req.send().await.map_err(InfraiError::Http)?;
            let status = response.status();

            if status == StatusCode::TOO_MANY_REQUESTS && attempt < 4 {
                let retry_after = response
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(Duration::from_secs)
                    .unwrap_or(backoff);
                tokio::time::sleep(retry_after).await;
                attempt += 1;
                backoff *= 2;
                continue;
            }

            let envelope: Envelope<T> = response.json().await.map_err(InfraiError::Decode)?;
            let _ = &envelope.metadata;
            if !envelope.ok {
                let err = envelope.error.unwrap_or(InfraiApiErrorBody {
                    code: "unknown_error".to_string(),
                    message: None,
                });
                return Err(InfraiError::Api {
                    status,
                    code: err.code,
                    message: err.message,
                });
            }

            return envelope.data.ok_or(InfraiError::MissingData);
        }
    }

    pub async fn account_webhooks_deliveries(&self, webhook_id: &str) -> Result<WebhookDeliveries, InfraiError> {
        self.send(Method::GET, &format!("/v1/account/webhooks/deliveries/{webhook_id}"), Option::<&()>::None)
            .await
    }

    pub async fn queue_push_subscribe(
        &self,
        queue: &str,
        body: &PushSubscribeRequest,
    ) -> Result<PushSubscribeResponse, InfraiError> {
        self.send(Method::POST, &format!("/v1/queue/push_subscribe/{queue}"), Some(body))
            .await
    }

    pub async fn queue_dlq_redrive(&self, queue: &str) -> Result<RedriveResponse, InfraiError> {
        self.send(Method::POST, &format!("/v1/queue/dlq/redrive/{queue}"), Some(&serde_json::json!({})))
            .await
    }
}

#[derive(Debug, Serialize)]
pub struct PushSubscribeRequest {
    pub url: String,
}

pub struct InfraiFacade {
    pub account: AccountGroup,
    pub queue: QueueGroup,
}

pub struct AccountGroup;
pub struct AccountWebhooksGroup;
pub struct QueueGroup;
pub struct QueueDlqGroup;

impl InfraiFacade {
    pub fn new() -> Self {
        Self {
            account: AccountGroup,
            queue: QueueGroup,
        }
    }
}

impl AccountGroup {
    pub fn webhooks(&self) -> AccountWebhooksGroup {
        AccountWebhooksGroup
    }
}

impl AccountWebhooksGroup {
    pub fn deliveries(&self) -> &'static str {
        "infrai.account.webhooks.deliveries"
    }
}

impl QueueGroup {
    pub fn push_subscribe(&self) -> &'static str {
        "infrai.queue.push_subscribe"
    }

    pub fn dlq(&self) -> QueueDlqGroup {
        QueueDlqGroup
    }
}

impl QueueDlqGroup {
    pub fn redrive(&self) -> &'static str {
        "infrai.queue.dlq.redrive"
    }
}
