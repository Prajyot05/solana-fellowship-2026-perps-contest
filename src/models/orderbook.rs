use std::{collections::BTreeMap, collections::HashMap};
use uuid::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Side {
    Bid,
    Ask
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenOrder {
    pub user_id: Uuid,
    pub qty: u32,
    pub filled_qty: u32,
    pub original_order_id: Uuid,
    pub isolated_margin: u64,
    pub side: Side,
    pub price: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Bid {
    pub total_qty: u32,
    pub orders: Vec<OpenOrder>
}

#[derive(Debug, Clone)]
pub struct Ask {
    pub total_qty: u32,
    pub orders: Vec<OpenOrder>
}

pub struct Orderbook {
    pub bids: BTreeMap<u32, Bid>,
    pub asks: BTreeMap<u32, Ask>,
    pub current_order_index: u32,
    pub symbol: String,
    pub mark_price: u64,
    pub all_orders: HashMap<Uuid, OpenOrder>, // order_id -> order
    pub fills: Vec<Fill>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fill {
    pub fill_id: Uuid,
    pub order_id: Uuid,
    pub user_id: Uuid,
    pub side: Side,
    pub price: u32,
    pub qty: u32,
    pub timestamp: u64,
}

impl Orderbook {
    pub fn new(symbol: String) -> Self {
        Self {
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            current_order_index: 0,
            symbol,
            mark_price: 0,
            all_orders: HashMap::new(),
            fills: Vec::new(),
        }
    }

    pub fn record_fill(&mut self, order_id: Uuid, user_id: Uuid, side: Side, price: u32, qty: u32) {
        let fill = Fill {
            fill_id: Uuid::new_v4(),
            order_id,
            user_id,
            side,
            price,
            qty,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        };
        self.fills.push(fill);
    }

    pub fn cancel_order(&mut self, order_id: Uuid) -> bool {
        if let Some(order) = self.all_orders.remove(&order_id) {
            // Remove from the appropriate book
            if order.qty - order.filled_qty > 0 {
                // Order is still on the book, need to remove it
                match order.side {
                    Side::Bid => {
                        // Find and remove from bids
                        for (_, bid_level) in self.bids.iter_mut() {
                            if let Some(pos) = bid_level.orders.iter().position(|o| o.original_order_id == order_id) {
                                let removed_order = bid_level.orders.remove(pos);
                                bid_level.total_qty -= removed_order.qty - removed_order.filled_qty;
                                break;
                            }
                        }
                        // Clean up empty levels
                        self.bids.retain(|_, level| level.total_qty > 0);
                    }
                    Side::Ask => {
                        // Find and remove from asks
                        for (_, ask_level) in self.asks.iter_mut() {
                            if let Some(pos) = ask_level.orders.iter().position(|o| o.original_order_id == order_id) {
                                let removed_order = ask_level.orders.remove(pos);
                                ask_level.total_qty -= removed_order.qty - removed_order.filled_qty;
                                break;
                            }
                        }
                        // Clean up empty levels
                        self.asks.retain(|_, level| level.total_qty > 0);
                    }
                }
            }
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match {
    pub taker: Uuid,
    pub maker: Uuid,
    pub price: u32,
    pub qty: u32
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderResponse {
    pub filled_qty: u32, // how much of the qty was filled immedietely
    pub on_book: u32, // how much of the qty was put on the book incase a limit order didnt fill completely
    pub left_qty: u32, // How much qty was left to be filled for a market order incase the book wasnt liquid
    pub matches: Vec<Match>
}

impl Orderbook {
    pub fn create_order(&mut self, side: Side, qty: u32, user_id: Uuid, original_order_id: Uuid, price: Option<u32>) -> OrderResponse {
        self.create_order_with_margin(side, qty, user_id, original_order_id, price, 0)
    }

    pub fn create_order_with_margin(&mut self, side: Side, qty: u32, user_id: Uuid, original_order_id: Uuid, price: Option<u32>, isolated_margin: u64) -> OrderResponse {
        let mut response = OrderResponse {
            filled_qty: 0,
            on_book: 0,
            left_qty: 0,
            matches: vec![]
        };

        if qty == 0 {
            return response;
        }

        match side {
            Side::Bid => {
                if let Some(limit_price) = price {
                    // Limit bid order
                    let mut remaining_qty = qty;
                    
                    // Try to match with existing asks (from lowest price first)
                    while remaining_qty > 0 {
                        if let Some((&ask_price, ask_level)) = self.asks.iter().next() {
                            if ask_price <= limit_price {
                                // Prices cross - match at ask price
                                let match_qty = remaining_qty.min(ask_level.total_qty);
                                response.filled_qty += match_qty;
                                remaining_qty -= match_qty;
                                
                                // Match with orders in FIFO order
                                let mut qty_to_match = match_qty;
                                for order in ask_level.orders.iter() {
                                    if qty_to_match == 0 {
                                        break;
                                    }
                                    let order_available = order.qty - order.filled_qty;
                                    let fill_qty = qty_to_match.min(order_available);
                                    
                                    response.matches.push(Match {
                                        taker: user_id,
                                        maker: order.user_id,
                                        price: ask_price,
                                        qty: fill_qty
                                    });
                                    
                                    qty_to_match -= fill_qty;
                                }
                                
                                // Update the ask level
                                if match_qty == ask_level.total_qty {
                                    // Remove the entire level
                                    self.asks.remove(&ask_price);
                                } else {
                                    // Partial fill - need to update orders
                                    // Since we can't mutate through iter, we'll remove and re-add
                                    let mut updated_orders = Vec::new();
                                    let mut total_filled = match_qty;
                                    
                                    for order in &ask_level.orders {
                                        let order_filled = order.qty - order.filled_qty;
                                        let fill = total_filled.min(order_filled);
                                        total_filled -= fill;
                                        
                                        if fill < order_filled {
                                            updated_orders.push(OpenOrder {
                                                user_id: order.user_id,
                                                qty: order.qty,
                                                filled_qty: order.filled_qty + fill,
                                                original_order_id: order.original_order_id,
                                                isolated_margin: order.isolated_margin,
                                                side: order.side,
                                                price: order.price,
                                            });
                                        }
                                        // If fully filled, don't add to updated_orders
                                    }
                                    
                                    self.asks.remove(&ask_price);
                                    if !updated_orders.is_empty() {
                                        let new_total = updated_orders.iter().map(|o| o.qty - o.filled_qty).sum();
                                        self.asks.insert(ask_price, Ask {
                                            total_qty: new_total,
                                            orders: updated_orders,
                                        });
                                    }
                                }
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    
                    // If any quantity remains, add to bids
                    if remaining_qty > 0 {
                        response.on_book = remaining_qty;
                        let order = OpenOrder {
                            user_id,
                            qty,
                            filled_qty: qty - remaining_qty,
                            original_order_id,
                            isolated_margin,
                            side: Side::Bid,
                            price: Some(limit_price),
                        };
                        self.all_orders.insert(original_order_id, order.clone());
                        
                        let bid_level = self.bids.entry(limit_price).or_insert(Bid {
                            total_qty: 0,
                            orders: Vec::new(),
                        });
                        bid_level.total_qty += remaining_qty;
                        bid_level.orders.push(order);
                    }
                } else {
                    // Market bid order - consume best asks (lowest prices)
                    let mut remaining_qty = qty;
                    
                    while remaining_qty > 0 {
                        if let Some((&ask_price, ask_level)) = self.asks.iter().next() {
                            let match_qty = remaining_qty.min(ask_level.total_qty);
                            response.filled_qty += match_qty;
                            remaining_qty -= match_qty;
                            
                            // Match with orders in FIFO order
                            let mut qty_to_match = match_qty;
                            for order in ask_level.orders.iter() {
                                if qty_to_match == 0 {
                                    break;
                                }
                                let order_available = order.qty - order.filled_qty;
                                let fill_qty = qty_to_match.min(order_available);
                                
                                response.matches.push(Match {
                                    taker: user_id,
                                    maker: order.user_id,
                                    price: ask_price,
                                    qty: fill_qty
                                });
                                
                                qty_to_match -= fill_qty;
                            }
                            
                            // Update or remove the ask level
                            if match_qty == ask_level.total_qty {
                                self.asks.remove(&ask_price);
                            } else {
                                let mut updated_orders = Vec::new();
                                let mut total_filled = match_qty;
                                
                                for order in &ask_level.orders {
                                    let order_filled = order.qty - order.filled_qty;
                                    let fill = total_filled.min(order_filled);
                                    total_filled -= fill;
                                    
                                    if fill < order_filled {
                                        updated_orders.push(OpenOrder {
                                            user_id: order.user_id,
                                            qty: order.qty,
                                            filled_qty: order.filled_qty + fill,
                                            original_order_id: order.original_order_id,
                                            isolated_margin: order.isolated_margin,
                                            side: order.side,
                                            price: order.price,
                                        });
                                    }
                                }
                                
                                self.asks.remove(&ask_price);
                                if !updated_orders.is_empty() {
                                    let new_total = updated_orders.iter().map(|o| o.qty - o.filled_qty).sum();
                                    self.asks.insert(ask_price, Ask {
                                        total_qty: new_total,
                                        orders: updated_orders,
                                    });
                                }
                            }
                        } else {
                            break;
                        }
                    }
                    
                    response.left_qty = remaining_qty;
                }
            }
            Side::Ask => {
                if let Some(limit_price) = price {
                    // Limit ask order
                    let mut remaining_qty = qty;
                    
                    // Try to match with existing bids (from highest price first)
                    while remaining_qty > 0 {
                        if let Some((&bid_price, bid_level)) = self.bids.iter().next_back() {
                            if bid_price >= limit_price {
                                // Prices cross - match at bid price
                                let match_qty = remaining_qty.min(bid_level.total_qty);
                                response.filled_qty += match_qty;
                                remaining_qty -= match_qty;
                                
                                // Match with orders in FIFO order
                                let mut qty_to_match = match_qty;
                                for order in bid_level.orders.iter() {
                                    if qty_to_match == 0 {
                                        break;
                                    }
                                    let order_available = order.qty - order.filled_qty;
                                    let fill_qty = qty_to_match.min(order_available);
                                    
                                    response.matches.push(Match {
                                        taker: user_id,
                                        maker: order.user_id,
                                        price: bid_price,
                                        qty: fill_qty
                                    });
                                    
                                    qty_to_match -= fill_qty;
                                }
                                
                                // Update the bid level
                                if match_qty == bid_level.total_qty {
                                    self.bids.remove(&bid_price);
                                } else {
                                    let mut updated_orders = Vec::new();
                                    let mut total_filled = match_qty;
                                    
                                    for order in &bid_level.orders {
                                        let order_filled = order.qty - order.filled_qty;
                                        let fill = total_filled.min(order_filled);
                                        total_filled -= fill;
                                        
                                        if fill < order_filled {
                                            updated_orders.push(OpenOrder {
                                                user_id: order.user_id,
                                                qty: order.qty,
                                                filled_qty: order.filled_qty + fill,
                                                original_order_id: order.original_order_id,
                                                isolated_margin: order.isolated_margin,
                                                side: order.side,
                                                price: order.price,
                                            });
                                        }
                                    }
                                    
                                    self.bids.remove(&bid_price);
                                    if !updated_orders.is_empty() {
                                        let new_total = updated_orders.iter().map(|o| o.qty - o.filled_qty).sum();
                                        self.bids.insert(bid_price, Bid {
                                            total_qty: new_total,
                                            orders: updated_orders,
                                        });
                                    }
                                }
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    
                    // If any quantity remains, add to asks
                    if remaining_qty > 0 {
                        response.on_book = remaining_qty;
                        let order = OpenOrder {
                            user_id,
                            qty,
                            filled_qty: qty - remaining_qty,
                            original_order_id,
                            isolated_margin,
                            side: Side::Ask,
                            price: Some(limit_price),
                        };
                        self.all_orders.insert(original_order_id, order.clone());
                        
                        let ask_level = self.asks.entry(limit_price).or_insert(Ask {
                            total_qty: 0,
                            orders: Vec::new(),
                        });
                        ask_level.total_qty += remaining_qty;
                        ask_level.orders.push(order);
                    }
                } else {
                    // Market ask order - consume best bids (highest prices)
                    let mut remaining_qty = qty;
                    
                    while remaining_qty > 0 {
                        if let Some((&bid_price, bid_level)) = self.bids.iter().next_back() {
                            let match_qty = remaining_qty.min(bid_level.total_qty);
                            response.filled_qty += match_qty;
                            remaining_qty -= match_qty;
                            
                            // Match with orders in FIFO order
                            let mut qty_to_match = match_qty;
                            for order in bid_level.orders.iter() {
                                if qty_to_match == 0 {
                                    break;
                                }
                                let order_available = order.qty - order.filled_qty;
                                let fill_qty = qty_to_match.min(order_available);
                                
                                response.matches.push(Match {
                                    taker: user_id,
                                    maker: order.user_id,
                                    price: bid_price,
                                    qty: fill_qty
                                });
                                
                                qty_to_match -= fill_qty;
                            }
                            
                            // Update or remove the bid level
                            if match_qty == bid_level.total_qty {
                                self.bids.remove(&bid_price);
                            } else {
                                let mut updated_orders = Vec::new();
                                let mut total_filled = match_qty;
                                
                                for order in &bid_level.orders {
                                    let order_filled = order.qty - order.filled_qty;
                                    let fill = total_filled.min(order_filled);
                                    total_filled -= fill;
                                    
                                    if fill < order_filled {
                                        updated_orders.push(OpenOrder {
                                            user_id: order.user_id,
                                            qty: order.qty,
                                            filled_qty: order.filled_qty + fill,
                                            original_order_id: order.original_order_id,
                                            isolated_margin: order.isolated_margin,
                                            side: order.side,
                                            price: order.price,
                                        });
                                    }
                                }
                                
                                self.bids.remove(&bid_price);
                                if !updated_orders.is_empty() {
                                    let new_total = updated_orders.iter().map(|o| o.qty - o.filled_qty).sum();
                                    self.bids.insert(bid_price, Bid {
                                        total_qty: new_total,
                                        orders: updated_orders,
                                    });
                                }
                            }
                        } else {
                            break;
                        }
                    }
                    
                    response.left_qty = remaining_qty;
                }
            }
        }
        
        response
    }
}
