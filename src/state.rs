use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, Mutex};
use uuid::Uuid;

use crate::models::{
    messaging::{BalanceMessage, BalanceResponse, MarketMessage, MarketResponse, OrderbookMessage, OrderbookResponse},
    orderbook::Side,
};

// ============== Application State ==============

#[derive(Clone)]
pub struct AppState {
    pub balance_sender: mpsc::Sender<(BalanceMessage, oneshot::Sender<BalanceResponse>)>,
    pub markets: Arc<Mutex<HashMap<String, mpsc::Sender<(OrderbookMessage, oneshot::Sender<OrderbookResponse>)>>>>,
    pub market_sender: mpsc::Sender<(MarketMessage, oneshot::Sender<MarketResponse>)>,
}

// ============== HTTP Request/Response Types ==============

#[derive(Debug, Deserialize)]
pub struct OnrampRequest {
    pub user_id: Uuid,
    pub amount: u64,
}

#[derive(Debug, Serialize)]
pub struct OnrampResponse {
    pub success: bool,
    pub new_balance: u64,
}

#[derive(Debug, Deserialize)]
pub struct PlaceOrderRequest {
    pub user_id: Uuid,
    pub side: Side,
    pub qty: u32,
    pub price: u32,  // Now required (was Option<u32>)
    pub isolated_margin: u64,
}

#[derive(Debug, Deserialize)]
pub struct CancelOrderRequest {
    pub user_id: Uuid,
    pub order_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct GetUserOrdersRequest {
    pub user_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct GetUserFillsRequest {
    pub user_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct CreateMarketRequest {
    pub symbol: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMarkPriceRequest {
    pub symbol: String,
    pub price: u64,
}