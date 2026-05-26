use actix_web::{web, HttpResponse, Responder};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::state::{AppState, OnrampRequest, OnrampResponse, PlaceOrderRequest, CancelOrderRequest, GetUserOrdersRequest, GetUserFillsRequest, CreateMarketRequest, UpdateMarkPriceRequest};
use crate::models::{
    messaging::{BalanceMessage, MarketMessage, OrderbookMessage},
};

pub async fn onramp(
    state: web::Data<AppState>,
    req: web::Json<OnrampRequest>,
) -> impl Responder {
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = state.balance_sender.send((BalanceMessage::Onramp {
        user_id: req.user_id,
        amount: req.amount,
    }, response_sender)).await;

    match response_receiver.await {
        Ok(crate::models::messaging::BalanceResponse::Success { balance }) => {
            HttpResponse::Ok().json(OnrampResponse {
                success: true,
                new_balance: balance,
            })
        }
        Ok(_) => HttpResponse::Ok().json(OnrampResponse {
            success: false,
            new_balance: 0,
        }),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn place_order(
    state: web::Data<AppState>,
    path: web::Path<String>,
    req: web::Json<PlaceOrderRequest>,
) -> impl Responder {
    let symbol = path.into_inner();
    let markets_guard = state.markets.lock().await;
    let orderbook_sender = match markets_guard.get(&symbol) {
        Some(sender) => sender.clone(),
        None => return HttpResponse::NotFound().finish(),
    };
    drop(markets_guard);
    
    let order_id = Uuid::new_v4();
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = orderbook_sender.send((OrderbookMessage::CreateOrder {
        side: req.side,
        qty: req.qty,
        user_id: req.user_id,
        original_order_id: order_id,
        price: req.price,  // Now required, not wrapped in Some()
        isolated_margin: req.isolated_margin,
    }, response_sender)).await;

    match response_receiver.await {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn cancel_order(
    state: web::Data<AppState>,
    path: web::Path<String>,
    req: web::Json<CancelOrderRequest>,
) -> impl Responder {
    let symbol = path.into_inner();
    let markets_guard = state.markets.lock().await;
    let orderbook_sender = match markets_guard.get(&symbol) {
        Some(sender) => sender.clone(),
        None => return HttpResponse::NotFound().finish(),
    };
    drop(markets_guard);
    
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = orderbook_sender.send((OrderbookMessage::CancelOrder {
        user_id: req.user_id,
        order_id: req.order_id,
    }, response_sender)).await;

    match response_receiver.await {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn get_orders(
    state: web::Data<AppState>,
    path: web::Path<String>,
    req: web::Json<GetUserOrdersRequest>,
) -> impl Responder {
    let symbol = path.into_inner();
    let markets_guard = state.markets.lock().await;
    let orderbook_sender = match markets_guard.get(&symbol) {
        Some(sender) => sender.clone(),
        None => return HttpResponse::NotFound().finish(),
    };
    drop(markets_guard);
    
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = orderbook_sender.send((OrderbookMessage::GetUserOrders {
        user_id: req.user_id,
    }, response_sender)).await;

    match response_receiver.await {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn get_fills(
    state: web::Data<AppState>,
    path: web::Path<String>,
    req: web::Json<GetUserFillsRequest>,
) -> impl Responder {
    let symbol = path.into_inner();
    let markets_guard = state.markets.lock().await;
    let orderbook_sender = match markets_guard.get(&symbol) {
        Some(sender) => sender.clone(),
        None => return HttpResponse::NotFound().finish(),
    };
    drop(markets_guard);
    
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = orderbook_sender.send((OrderbookMessage::GetUserFills {
        user_id: req.user_id,
    }, response_sender)).await;

    match response_receiver.await {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn create_market(
    state: web::Data<AppState>,
    req: web::Json<CreateMarketRequest>,
) -> impl Responder {
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = state.market_sender.send((MarketMessage::CreateMarket {
        symbol: req.symbol.clone(),
    }, response_sender)).await;

    match response_receiver.await {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn update_mark_price(
    state: web::Data<AppState>,
    req: web::Json<UpdateMarkPriceRequest>,
) -> impl Responder {
    let markets_guard = state.markets.lock().await;
    let orderbook_sender = match markets_guard.get(&req.symbol) {
        Some(sender) => sender.clone(),
        None => return HttpResponse::NotFound().finish(),
    };
    drop(markets_guard);
    
    let (response_sender, response_receiver) = oneshot::channel();
    
    let _ = orderbook_sender.send((OrderbookMessage::UpdateMarkPrice {
        symbol: req.symbol.clone(),
        price: req.price,
    }, response_sender)).await;

    match response_receiver.await {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}