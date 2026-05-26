use std::cmp::min;

use tokio::sync::{mpsc, oneshot};

use crate::models::{
    messaging::{
        BalanceMessage, BalanceResponse, FillInfo, OrderbookMessage, OrderbookResponse,
        UserOrderInfo,
    },
    orderbook::{Orderbook, Side},
};

pub async fn orderbook_thread(
    symbol: String,
    mut receiver: mpsc::Receiver<(OrderbookMessage, oneshot::Sender<OrderbookResponse>)>,
    balance_sender: mpsc::Sender<(
        BalanceMessage,
        oneshot::Sender<crate::models::messaging::BalanceResponse>,
    )>,
) {
    let mut orderbook = Orderbook::new(symbol.clone());

    while let Some((message, response_sender)) = receiver.recv().await {
        let response = match message {
            OrderbookMessage::CreateOrder {
                side,
                qty,
                user_id,
                original_order_id,
                price,
                isolated_margin,
            } => {
                // Only support limit orders (price must be provided)
                // Since price is now u32, we can just check if it's a reasonable value
                // (no validation needed as price is required)

                // Check and reserve balance before creating order
                let (check_sender, check_receiver) = oneshot::channel();
                let _ = balance_sender
                    .send((
                        BalanceMessage::CheckBalance {
                            user_id,
                            amount: isolated_margin,
                        },
                        check_sender,
                    ))
                    .await;

                let has_balance = match check_receiver.await {
                    Ok(BalanceResponse::Success { .. }) => true,
                    _ => false,
                };

                if !has_balance {
                    let _ = response_sender.send(OrderbookResponse::Error {
                        message: "Insufficient balance".to_string(),
                    });
                    continue;
                }

                // Reserve the margin
                let (reserve_sender, reserve_receiver) = oneshot::channel();
                let _ = balance_sender
                    .send((
                        BalanceMessage::ReserveBalance {
                            user_id,
                            amount: isolated_margin,
                        },
                        reserve_sender,
                    ))
                    .await;

                let reserve_success = match reserve_receiver.await {
                    Ok(BalanceResponse::Success { .. }) => true,
                    _ => false,
                };

                if !reserve_success {
                    let _ = response_sender.send(OrderbookResponse::Error {
                        message: "Failed to reserve balance".to_string(),
                    });
                    continue;
                }

                let order_response =
                    orderbook.create_order(side, qty, user_id, original_order_id, Some(price));

                // Record fills for the matches and update positions
                let total_filled = order_response.filled_qty;
                for match_info in &order_response.matches {
                    orderbook.record_fill(
                        original_order_id,
                        match_info.taker,
                        side,
                        match_info.price,
                        match_info.qty,
                    );
                    orderbook.record_fill(
                        original_order_id,
                        match_info.maker,
                        side,
                        match_info.price,
                        match_info.qty,
                    );

                    // Update positions for both taker and maker
                    let fill_price = match_info.price as u64;
                    let fill_qty = match_info.qty as i64;

                    // For limit orders, margin is only reserved by the taker (the one placing the order)
                    // and allocated proportionally to fills

                    // Calculate margin for this specific fill (proportional allocation)
                    let margin_for_fill = if total_filled > 0 {
                        (isolated_margin * match_info.qty as u64) / total_filled as u64
                    } else {
                        0
                    };

                    // Taker position update (the one who placed the order)
                    let taker_size = if side == Side::Bid {
                        fill_qty
                    } else {
                        -fill_qty
                    };
                    let (taker_response_sender, taker_response_receiver) = oneshot::channel();
                    let _ = balance_sender
                        .send((
                            BalanceMessage::UpdatePosition {
                                user_id: match_info.taker,
                                symbol: symbol.clone(),
                                size: taker_size,
                                entry_price: fill_price,
                                isolated_margin: margin_for_fill,
                            },
                            taker_response_sender,
                        ))
                        .await;
                    let _ = taker_response_receiver.await;

                    // Maker position update (opposite side, no margin allocation)
                    let maker_size = if side == Side::Bid {
                        -fill_qty
                    } else {
                        fill_qty
                    };
                    let (maker_response_sender, maker_response_receiver) = oneshot::channel();
                    let _ = balance_sender
                        .send((
                            BalanceMessage::UpdatePosition {
                                user_id: match_info.maker,
                                symbol: symbol.clone(),
                                size: maker_size,
                                entry_price: fill_price,
                                isolated_margin: 0, // Maker's margin was already reserved when they placed their order
                            },
                            maker_response_sender,
                        ))
                        .await;
                    let _ = maker_response_receiver.await;
                }

                // Release unused margin if order was not fully filled
                if order_response.filled_qty < qty {
                    let unused_margin =
                        (isolated_margin * (qty - order_response.filled_qty) as u64) / qty as u64;
                    if unused_margin > 0 {
                        let (release_sender, release_receiver) = oneshot::channel();
                        let _ = balance_sender
                            .send((
                                BalanceMessage::ReleaseBalance {
                                    user_id,
                                    amount: unused_margin,
                                },
                                release_sender,
                            ))
                            .await;
                        let _ = release_receiver.await;
                    }
                }

                OrderbookResponse::OrderCreated {
                    response: order_response,
                }
            }
            OrderbookMessage::CancelOrder { user_id, .. } => {
                // Cancel the limit order
                let (response_sender, response_receiver) = oneshot::channel();
                let _ = balance_sender
                    .send((
                        BalanceMessage::ReleaseBalance { user_id, amount: 0 }, // Will be calculated based on remaining qty
                        response_sender,
                    ))
                    .await;
                let _ = response_receiver.await;

                // TODO: Implement actual order cancellation logic
                // For now, return success
                OrderbookResponse::OrderCancelled
            }
            OrderbookMessage::GetOrderBook => {
                let bids: Vec<(u32, u32)> = orderbook
                    .bids
                    .iter()
                    .map(|(price, level)| (*price, level.total_qty))
                    .collect();
                let asks: Vec<(u32, u32)> = orderbook
                    .asks
                    .iter()
                    .map(|(price, level)| (*price, level.total_qty))
                    .collect();
                OrderbookResponse::OrderBook { bids, asks }
            }
            OrderbookMessage::GetUserOrders { user_id } => {
                let orders: Vec<UserOrderInfo> = orderbook
                    .all_orders
                    .values()
                    .filter(|order| order.user_id == user_id)
                    .map(|order| UserOrderInfo {
                        order_id: order.original_order_id,
                        side: order.side,
                        qty: order.qty,
                        filled_qty: order.filled_qty,
                        price: order.price.unwrap(), // Now required, unwrap the option
                        isolated_margin: order.isolated_margin,
                    })
                    .collect();
                OrderbookResponse::UserOrders { orders }
            }
            OrderbookMessage::GetUserFills { user_id } => {
                let fills: Vec<FillInfo> = orderbook
                    .fills
                    .iter()
                    .filter(|fill| fill.user_id == user_id)
                    .map(|fill| FillInfo {
                        fill_id: fill.fill_id,
                        order_id: fill.order_id,
                        side: fill.side,
                        price: fill.price,
                        qty: fill.qty,
                        timestamp: fill.timestamp,
                    })
                    .collect();
                OrderbookResponse::UserFills { fills }
            }
            OrderbookMessage::UpdateMarkPrice { symbol: _, price } => {
                orderbook.mark_price = price;

                // DONE, yay: Liquidation logic: check all positions for this symbol and match against orderbook.
                // Assume in tests there will always be an order on the book available to liquidate the
                // users order

                // 1. Detect liquidatable positions when mark price updates
                let positions_for_this_symbol =
                    get_positions_for_symbol(symbol.clone(), &balance_sender).await;

                for pos in positions_for_this_symbol {
                    if pos.1.liquidation_price.is_none() {
                        continue;
                    }
                    let mut remaining_qty = pos.1.size.abs() as u32;
                    let mut fill_records: Vec<(uuid::Uuid, u64, u32)> = Vec::new();
                    let mut weighted_fill_value: u64 = 0;

                    // For long positions: Liquidate if mark_price < liquidation_price
                    if pos.1.size > 0 {
                        // When liquidating a long position: Match against existing BID orders in the orderbook (sell to close)
                        if orderbook.mark_price < pos.1.liquidation_price.unwrap() {
                            // Use the best available prices in the orderbook
                            let bid_prices: Vec<u32> =
                                orderbook.bids.keys().copied().rev().collect();
                            for price in bid_prices {
                                let this_price_orders = match orderbook.bids.get_mut(&price) {
                                    Some(p) => p,
                                    None => continue,
                                };
                                let mut completed = false;
                                for order in this_price_orders.orders.iter_mut() {
                                    if remaining_qty == 0 {
                                        completed = true;
                                        break;
                                    }

                                    let available = order.qty.saturating_sub(order.filled_qty);
                                    if available == 0 {
                                        continue;
                                    }

                                    let qty_to_fill = min(available, remaining_qty);
                                    order.filled_qty += qty_to_fill;
                                    this_price_orders.total_qty -= qty_to_fill;
                                    remaining_qty -= qty_to_fill;
                                    weighted_fill_value += (price as u64) * (qty_to_fill as u64);

                                    fill_records.push((order.user_id, price as u64, qty_to_fill));
                                }
                                if completed {
                                    break;
                                }
                            }
                            orderbook.bids.retain(|_, level| {
                                level.orders.retain(|o| o.filled_qty < o.qty);
                                level.total_qty > 0
                            });
                        }
                    }
                    // For short positions: Liquidate if mark_price > liquidation_price
                    else if pos.1.size < 0 {
                        // When liquidating a short position: Match against existing ASK orders in the orderbook (buy to cover)
                        if orderbook.mark_price > pos.1.liquidation_price.unwrap() {
                            // Use the best available prices in the orderbook
                            let ask_prices: Vec<u32> = orderbook.asks.keys().copied().collect();
                            for price in ask_prices {
                                let this_price_orders = match orderbook.asks.get_mut(&price) {
                                    Some(p) => p,
                                    None => continue,
                                };
                                let mut completed = false;
                                for order in this_price_orders.orders.iter_mut() {
                                    if remaining_qty == 0 {
                                        completed = true;
                                        break;
                                    }

                                    let available = order.qty.saturating_sub(order.filled_qty);
                                    if available == 0 {
                                        continue;
                                    }

                                    let qty_to_fill = min(available, remaining_qty);
                                    order.filled_qty += qty_to_fill;
                                    this_price_orders.total_qty -= qty_to_fill;
                                    remaining_qty -= qty_to_fill;
                                    weighted_fill_value += (price as u64) * (qty_to_fill as u64);

                                    fill_records.push((order.user_id, price as u64, qty_to_fill));
                                }
                                if completed {
                                    break;
                                }
                            }
                            orderbook.asks.retain(|_, level| {
                                level.orders.retain(|o| o.filled_qty < o.qty);
                                level.total_qty > 0
                            });
                        }
                    }
                    let filled_qty = (pos.1.size as u32).checked_sub(remaining_qty);

                    for (maker_user_id, fill_price, fill_qty) in fill_records {
                        let diff = if pos.1.size > 0 {
                            fill_qty as i64
                        } else {
                            -(fill_qty as i64)
                        };

                        let (pos_sender, pos_rceiver) = oneshot::channel();
                        let _ = balance_sender
                            .send((
                                BalanceMessage::UpdatePosition {
                                    user_id: maker_user_id,
                                    symbol: symbol.clone(),
                                    size: diff,
                                    entry_price: fill_price,
                                    isolated_margin: 0,
                                },
                                pos_sender,
                            ))
                            .await;
                        let _ = pos_rceiver.await;
                    }
                    // Close the liquidated user's position (reduce size to 0)
                    let size_delta = -pos.1.size;
                    let (close_sender, close_receiver) = oneshot::channel();

                    let _ = balance_sender
                        .send((
                            BalanceMessage::UpdatePosition {
                                user_id: pos.0,
                                symbol: symbol.clone(),
                                size: size_delta,
                                entry_price: pos.1.entry_price,
                                isolated_margin: 0,
                            },
                            close_sender,
                        ))
                        .await;
                    let _ = close_receiver.await;

                    // Return remaining margin to the liquidated user
                    let entry = pos.1.entry_price;
                    let margin = pos.1.isolated_margin;
                    let qty = filled_qty.unwrap() as u64;

                    let remaining_margin = if pos.1.size > 0 {
                        let proceeds = weighted_fill_value;
                        let cost = entry * qty;
                        if proceeds >= cost {
                            margin.saturating_add(proceeds - cost)
                        } else {
                            margin.saturating_sub(cost - proceeds)
                        }
                    } else {
                        let sell = entry * qty;
                        let repurchase = weighted_fill_value;
                        if sell >= repurchase {
                            margin.saturating_add(sell - repurchase)
                        } else {
                            margin.saturating_sub(repurchase - sell)
                        }
                    };

                    // Return any remaining margin to the user's balance
                    if remaining_margin > 0 {
                        let (release_sender, release_receiver) = oneshot::channel();
                        let _ = balance_sender
                            .send((
                                BalanceMessage::ReleaseBalance {
                                    user_id: pos.0,
                                    amount: remaining_margin,
                                },
                                release_sender,
                            ))
                            .await;
                        let _ = release_receiver.await;
                    }
                }
                // Let's gooooo
                OrderbookResponse::MarkPriceUpdated
            }
        };

        let _ = response_sender.send(response);
    }
}

// Helper function to get all positions for a symbol -- This might be useful
async fn get_positions_for_symbol(
    symbol: String,
    balance_sender: &mpsc::Sender<(
        crate::models::messaging::BalanceMessage,
        oneshot::Sender<crate::models::messaging::BalanceResponse>,
    )>,
) -> Vec<(uuid::Uuid, crate::models::user::Position)> {
    let (response_sender, response_receiver) = oneshot::channel();
    let _ = balance_sender
        .send((
            crate::models::messaging::BalanceMessage::GetPositionsForSymbol { symbol },
            response_sender,
        ))
        .await;

    match response_receiver.await {
        Ok(crate::models::messaging::BalanceResponse::PositionsForSymbol { positions }) => {
            positions
        }
        _ => {
            vec![]
        }
    }
}
