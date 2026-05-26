use uuid::Uuid;
use serde::{Deserialize, Serialize};
use crate::models::orderbook::{Side, OrderResponse};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BalanceMessage {
    Onramp { user_id: Uuid, amount: u64 },
    CheckBalance { user_id: Uuid, amount: u64 },
    ReserveBalance { user_id: Uuid, amount: u64 },
    ReleaseBalance { user_id: Uuid, amount: u64 },
    GetBalance { user_id: Uuid },
    UpdatePosition {
        user_id: Uuid,
        symbol: String,
        size: i64,
        entry_price: u64,
        isolated_margin: u64,
    },
    GetPosition { user_id: Uuid, symbol: String },
    GetPositionsForSymbol { symbol: String }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BalanceResponse {
    Success { balance: u64 },
    InsufficientFunds,
    Balance { amount: u64 },
    Error { message: String },
    PositionUpdated,
    PositionInfo { position: Option<crate::models::user::Position> },
    PositionsForSymbol { positions: Vec<(Uuid, crate::models::user::Position)> },
}

impl BalanceResponse {
    pub fn get_balance(&self) -> Option<u64> {
        match self {
            BalanceResponse::Success { balance } => Some(*balance),
            BalanceResponse::Balance { amount } => Some(*amount),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OrderbookMessage {
    CreateOrder {
        side: Side,
        qty: u32,
        user_id: Uuid,
        original_order_id: Uuid,
        price: u32,  // Now required (was Option<u32>)
        isolated_margin: u64,
    },
    CancelOrder {
        user_id: Uuid,
        order_id: Uuid,
    },
    GetOrderBook,
    GetUserOrders { user_id: Uuid },
    GetUserFills { user_id: Uuid },
    UpdateMarkPrice { symbol: String, price: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OrderbookResponse {
    OrderCreated { response: OrderResponse },
    OrderCancelled,
    OrderBook { bids: Vec<(u32, u32)>, asks: Vec<(u32, u32)> }, // price -> total_qty
    UserOrders { orders: Vec<UserOrderInfo> },
    UserFills { fills: Vec<FillInfo> },
    MarkPriceUpdated,
    Error { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserOrderInfo {
    pub order_id: Uuid,
    pub side: Side,
    pub qty: u32,
    pub filled_qty: u32,
    pub price: u32,  // Now required (was Option<u32>)
    pub isolated_margin: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillInfo {
    pub fill_id: Uuid,
    pub order_id: Uuid,
    pub side: Side,
    pub price: u32,
    pub qty: u32,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MarketMessage {
    CreateMarket { symbol: String },
    GetMarket { symbol: String },
    ListMarkets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MarketResponse {
    MarketCreated { symbol: String },
    MarketInfo { symbol: String, exists: bool },
    MarketsList { symbols: Vec<String> },
    Error { message: String },
}