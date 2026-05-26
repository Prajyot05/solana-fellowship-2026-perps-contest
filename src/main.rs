use actix_web::{web, App, HttpServer};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

use perps_rust::state::AppState;
use perps_rust::handlers;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Create channels for message passing with oneshot responses
    let (balance_sender, balance_receiver) = mpsc::channel(1000);
    let (market_sender, market_receiver) = mpsc::channel(1000);
    
    // Create shared state
    let markets: Arc<Mutex<HashMap<String, mpsc::Sender<(
        perps_rust::models::messaging::OrderbookMessage,
        tokio::sync::oneshot::Sender<perps_rust::models::messaging::OrderbookResponse>
    )>>>> = Arc::new(Mutex::new(HashMap::new()));
    
    // Spawn balance manager thread
    tokio::spawn(perps_rust::balance_manager::balance_manager(balance_receiver));
    
    // Spawn market manager thread
    let markets_clone = Arc::clone(&markets);
    let balance_sender_clone = balance_sender.clone();
    tokio::spawn(perps_rust::market_manager::market_manager(market_receiver, markets_clone, balance_sender_clone));
    
    // Create application state
    let app_state = AppState {
        balance_sender,
        markets,
        market_sender,
    };
    
    // Bind HTTP server
    let bind_address = "0.0.0.0:3000";
    println!("Server running on http://{}", bind_address);
    
    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(app_state.clone()))
            // User endpoints
            .route("/onramp", web::post().to(handlers::onramp))
            .route("/order/{symbol}", web::post().to(handlers::place_order))
            .route("/order/{symbol}/cancel", web::post().to(handlers::cancel_order))
            .route("/orders/{symbol}", web::post().to(handlers::get_orders))
            .route("/fills/{symbol}", web::post().to(handlers::get_fills))
            // Admin endpoints
            .route("/admin/market", web::post().to(handlers::create_market))
            // Binance price endpoint
            .route("/binance/price", web::post().to(handlers::update_mark_price))
    })
    .bind(bind_address)?
    .run()
    .await
}