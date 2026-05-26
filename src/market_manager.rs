use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, Mutex};

use crate::models::messaging::{MarketMessage, MarketResponse, OrderbookMessage, OrderbookResponse, BalanceMessage};

pub async fn market_manager(
    mut receiver: mpsc::Receiver<(MarketMessage, oneshot::Sender<MarketResponse>)>,
    markets: Arc<Mutex<HashMap<String, mpsc::Sender<(OrderbookMessage, oneshot::Sender<OrderbookResponse>)>>>>,
    balance_sender: mpsc::Sender<(BalanceMessage, oneshot::Sender<crate::models::messaging::BalanceResponse>)>,
) {
    while let Some((message, response_sender)) = receiver.recv().await {
        let response = match message {
            MarketMessage::CreateMarket { symbol } => {
                let mut markets_guard = markets.lock().await;
                if !markets_guard.contains_key(&symbol) {
                    let (orderbook_sender, orderbook_receiver) = mpsc::channel(1000);
                    markets_guard.insert(symbol.clone(), orderbook_sender);
                    drop(markets_guard);
                    
                    // Spawn orderbook thread for this market
                    let symbol_clone = symbol.clone();
                    let balance_sender_clone = balance_sender.clone();
                    tokio::spawn(async move {
                        crate::orderbook_thread::orderbook_thread(symbol_clone, orderbook_receiver, balance_sender_clone).await;
                    });
                } else {
                    drop(markets_guard);
                }
                MarketResponse::MarketCreated { symbol }
            }
            MarketMessage::GetMarket { symbol: _ } => {
                MarketResponse::Error { message: "Not implemented".to_string() }
            }
            MarketMessage::ListMarkets => {
                let markets_guard = markets.lock().await;
                let symbols: Vec<String> = markets_guard.keys().cloned().collect();
                drop(markets_guard);
                MarketResponse::MarketsList { symbols }
            }
        };

        let _ = response_sender.send(response);
    }
}