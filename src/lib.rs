pub mod models;
pub mod state;
pub mod balance_manager;
pub mod market_manager;
pub mod orderbook_thread;
pub mod handlers;

#[cfg(test)]
mod tests {
    use uuid::Uuid;
    use crate::models::user::User;
    use crate::models::orderbook::{Orderbook, Side};

    #[test]
    fn test_position_update_long() {
        let mut user = User::new(Uuid::new_v4());
        user.update_position("BTC".to_string(), 100, 50000, 1000000);
        
        let position = user.get_position("BTC").unwrap();
        assert_eq!(position.size, 100);
        assert_eq!(position.entry_price, 50000);
        assert_eq!(position.isolated_margin, 1000000);
        assert_eq!(position.bankruptcy_price, 40000); // 50000 - (1000000/100)
        assert!(position.liquidation_price.is_some());
    }

    #[test]
    fn test_position_update_short() {
        let mut user = User::new(Uuid::new_v4());
        user.update_position("BTC".to_string(), -100, 50000, 1000000);
        
        let position = user.get_position("BTC").unwrap();
        assert_eq!(position.size, -100);
        assert_eq!(position.entry_price, 50000);
        assert_eq!(position.isolated_margin, 1000000);
        assert_eq!(position.bankruptcy_price, 60000); // 50000 + (1000000/100)
        assert!(position.liquidation_price.is_some());
    }

    #[test]
    fn test_position_liquidation_price_long() {
        let mut user = User::new(Uuid::new_v4());
        user.update_position("BTC".to_string(), 100, 50000, 1000000);
        
        let position = user.get_position("BTC").unwrap();
        let expected_liquidation = (position.bankruptcy_price as f64 * 1.1) as u64;
        assert_eq!(position.liquidation_price, Some(expected_liquidation));
    }

    #[test]
    fn test_position_liquidation_price_short() {
        let mut user = User::new(Uuid::new_v4());
        user.update_position("BTC".to_string(), -100, 50000, 1000000);
        
        let position = user.get_position("BTC").unwrap();
        let expected_liquidation = (position.bankruptcy_price as f64 * 0.9) as u64;
        assert_eq!(position.liquidation_price, Some(expected_liquidation));
    }

    #[test]
    fn test_position_update_accumulates() {
        let mut user = User::new(Uuid::new_v4());
        user.update_position("BTC".to_string(), 100, 50000, 1000000);
        user.update_position("BTC".to_string(), 50, 51000, 500000);
        
        let position = user.get_position("BTC").unwrap();
        assert_eq!(position.size, 150);
        assert_eq!(position.isolated_margin, 1500000);
        // Entry price should be weighted average
        assert!(position.entry_price >= 50000 && position.entry_price <= 51000);
    }

    #[test]
    fn test_balance_reservation_flow() {
        let mut user = User::new(Uuid::new_v4());
        
        // Onramp some balance
        user.add_balance(10000);
        assert_eq!(user.balance, 10000);
        
        // Reserve balance
        let result = user.subtract_balance(5000);
        assert!(result.is_ok());
        assert_eq!(user.balance, 5000);
        
        // Release balance back
        user.add_balance(5000);
        assert_eq!(user.balance, 10000);
    }

    #[test]
    fn test_insufficient_balance_reservation() {
        let mut user = User::new(Uuid::new_v4());
        
        // Onramp small amount
        user.add_balance(1000);
        
        // Try to reserve more than available
        let result = user.subtract_balance(5000);
        assert!(result.is_err());
        assert_eq!(user.balance, 1000); // Balance should remain unchanged
    }

    #[test]
    fn test_margin_calculation_on_partial_fill() {
        // Test that margin is correctly calculated for partial fills
        let isolated_margin = 1000u64;
        let order_qty = 100u32;
        let filled_qty = 30u32;
        
        // Calculate unused margin (what should be released)
        let unused_margin = (isolated_margin * (order_qty - filled_qty) as u64) / order_qty as u64;
        assert_eq!(unused_margin, 700); // 1000 * (70/100) = 700
        
        // Calculate margin used for the fill
        let used_margin = (isolated_margin * filled_qty as u64) / order_qty as u64;
        assert_eq!(used_margin, 300); // 1000 * (30/100) = 300
        
        // Total should equal original margin
        assert_eq!(unused_margin + used_margin, isolated_margin);
    }

    #[test]
    fn test_margin_calculation_on_no_fill() {
        // Test that margin is correctly released when order cannot be filled
        let isolated_margin = 1000u64;
        let order_qty = 100u32;
        let filled_qty = 0u32;
        
        // All margin should be released
        let unused_margin = (isolated_margin * (order_qty - filled_qty) as u64) / order_qty as u64;
        assert_eq!(unused_margin, 1000); // All margin released
    }

    #[test]
    fn test_margin_allocation_across_multiple_fills() {
        // Test margin allocation when an order matches against multiple orders
        let isolated_margin = 1000u64;
        let total_filled = 100u32;
        
        // Simulate 3 fills: 30, 40, 30
        let fill1_qty = 30u32;
        let fill2_qty = 40u32;
        let fill3_qty = 30u32;
        
        let margin1 = (isolated_margin * fill1_qty as u64) / total_filled as u64;
        let margin2 = (isolated_margin * fill2_qty as u64) / total_filled as u64;
        let margin3 = (isolated_margin * fill3_qty as u64) / total_filled as u64;
        
        assert_eq!(margin1, 300); // 1000 * 30/100 = 300
        assert_eq!(margin2, 400); // 1000 * 40/100 = 400
        assert_eq!(margin3, 300); // 1000 * 30/100 = 300
        
        // Total allocated margin should equal original margin
        assert_eq!(margin1 + margin2 + margin3, isolated_margin);
    }

    #[test]
    fn test_balance_state_transitions() {
        let mut user = User::new(Uuid::new_v4());
        
        // Initial state
        assert_eq!(user.balance, 0);
        
        // Onramp
        user.add_balance(10000);
        assert_eq!(user.balance, 10000);
        
        // Reserve for order
        user.subtract_balance(3000).unwrap();
        assert_eq!(user.balance, 7000);
        
        // Partial fill - release some margin
        user.add_balance(1000); // Release 1000 back
        assert_eq!(user.balance, 8000);
        
        // Another order
        user.subtract_balance(2000).unwrap();
        assert_eq!(user.balance, 6000);
        
        // Full fill completion - no release needed (margin used for position)
        assert_eq!(user.balance, 6000);
    }

    #[test]
    fn fully_filled_orders_removed_from_level() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Ask,
            10,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Bid,
            10,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        let ask_level = ob.asks.get(&100);

        assert!(ask_level.is_none());
    }

    #[test]
    fn partially_filled_order_remains_on_book() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Ask,
            10,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Bid,
            4,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        let ask_level = ob.asks.get(&100).unwrap();

        assert_eq!(ask_level.total_qty, 6);
        assert_eq!(ask_level.orders.len(), 1);

        let order = &ask_level.orders[0];

        assert_eq!(order.qty, 10);
        assert_eq!(order.filled_qty, 4);
    }

    #[test]
    fn empty_bid_levels_removed_after_fill() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Bid,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(101),
        );

        ob.create_order(
            Side::Ask,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        assert!(ob.bids.get(&101).is_none());
    }

    #[test]
    fn empty_ask_levels_removed_after_fill() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Ask,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Bid,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        assert!(ob.asks.get(&100).is_none());
    }

    #[test]
    fn limit_bid_consumes_best_prices_first() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Ask,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(99),
        );

        ob.create_order(
            Side::Ask,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Ask,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(101),
        );

        let resp = ob.create_order(
            Side::Bid,
            12,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(102), // Limit bid at 102, should match with asks up to 102
        );

        assert_eq!(resp.filled_qty, 12);

        assert_eq!(resp.matches.len(), 3);

        assert_eq!(resp.matches[0].price, 99);
        assert_eq!(resp.matches[1].price, 100);
        assert_eq!(resp.matches[2].price, 101);

        assert_eq!(resp.matches[2].qty, 2);
    }

    #[test]
    fn limit_ask_consumes_best_bids_first() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Bid,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(101),
        );

        ob.create_order(
            Side::Bid,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Bid,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(99),
        );

        let resp = ob.create_order(
            Side::Ask,
            12,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(98), // Limit ask at 98, should match with bids down to 98
        );

        assert_eq!(resp.filled_qty, 12);

        assert_eq!(resp.matches.len(), 3);

        assert_eq!(resp.matches[0].price, 101);
        assert_eq!(resp.matches[1].price, 100);
        assert_eq!(resp.matches[2].price, 99);

        assert_eq!(resp.matches[2].qty, 2);
    }

    #[test]
    fn fifo_preserved_after_partial_fill() {
        let mut ob = Orderbook::new("SOL".to_string());

        let maker1 = Uuid::new_v4();
        let maker2 = Uuid::new_v4();

        ob.create_order(
            Side::Ask,
            10,
            maker1,
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Ask,
            10,
            maker2,
            Uuid::new_v4(),
            Some(100),
        );

        ob.create_order(
            Side::Bid,
            5,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        let resp = ob.create_order(
            Side::Bid,
            10,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        assert_eq!(resp.matches.len(), 2);

        assert_eq!(resp.matches[0].maker, maker1);
        assert_eq!(resp.matches[0].qty, 5);

        assert_eq!(resp.matches[1].maker, maker2);
        assert_eq!(resp.matches[1].qty, 5);
    }

    #[test]
    fn non_crossing_limit_order_rests_on_book() {
        let mut ob = Orderbook::new("SOL".to_string());

        ob.create_order(
            Side::Ask,
            10,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(105),
        );

        let resp = ob.create_order(
            Side::Bid,
            10,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(100),
        );

        assert_eq!(resp.filled_qty, 0);
        assert_eq!(resp.on_book, 10);

        assert!(ob.bids.get(&100).is_some());
    }

    #[test]
fn zero_qty_limit_order() {
    let mut ob = Orderbook::new("SOL".to_string());

    let resp = ob.create_order(
        Side::Bid,
        0,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.on_book, 0);
    assert_eq!(resp.matches.len(), 0);
}

#[test]
fn zero_qty_limit_order_on_empty_book() {
    let mut ob = Orderbook::new("SOL".to_string());

    let resp = ob.create_order(
        Side::Bid,
        0,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.on_book, 0);
    assert_eq!(resp.matches.len(), 0);
}

#[test]
fn zero_qty_limit_order_ask_side() {
    let mut ob = Orderbook::new("SOL".to_string());

    let resp = ob.create_order(
        Side::Ask,
        0,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.on_book, 0);
    assert_eq!(resp.matches.len(), 0);
}

#[test]
fn limit_bid_on_empty_book() {
    let mut ob = Orderbook::new("SOL".to_string());

    let resp = ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    // Limit order should rest on book when no matching orders
    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.on_book, 10);
    assert_eq!(resp.matches.len(), 0);
}

#[test]
fn limit_ask_on_empty_book() {
    let mut ob = Orderbook::new("SOL".to_string());

    let resp = ob.create_order(
        Side::Ask,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    // Limit order should rest on book when no matching orders
    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.on_book, 10);
    assert_eq!(resp.matches.len(), 0);
}

#[test]
fn exact_price_cross_matches() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Ask,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    let resp = ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    assert_eq!(resp.filled_qty, 10);
    assert_eq!(resp.matches.len(), 1);
    assert_eq!(resp.matches[0].price, 100);
}

#[test]
fn bid_below_ask_does_not_match() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Ask,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(101),
    );

    let resp = ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.matches.len(), 0);

    assert!(ob.bids.get(&100).is_some());
    assert!(ob.asks.get(&101).is_some());
}

#[test]
fn ask_above_bid_does_not_match() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    let resp = ob.create_order(
        Side::Ask,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(101),
    );

    assert_eq!(resp.filled_qty, 0);
    assert_eq!(resp.matches.len(), 0);

    assert!(ob.bids.get(&100).is_some());
    assert!(ob.asks.get(&101).is_some());
}

#[test]
fn partial_limit_fill_when_insufficient_liquidity() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Ask,
        5,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    let resp = ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100), // Limit bid at 100
    );

    assert_eq!(resp.filled_qty, 5);
    assert_eq!(resp.on_book, 5); // Limit order: remaining rests on book
    assert_eq!(resp.matches.len(), 1);
}

#[test]
fn multiple_orders_same_price_accumulate_total_qty() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Bid,
        5,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    ob.create_order(
        Side::Bid,
        7,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    let level = ob.bids.get(&100).unwrap();

    assert_eq!(level.total_qty, 12);
    assert_eq!(level.orders.len(), 2);
}

#[test]
fn partial_fill_updates_total_qty_correctly() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    ob.create_order(
        Side::Ask,
        4,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    let bid_level = ob.bids.get(&100).unwrap();

    assert_eq!(bid_level.total_qty, 6);
}

#[test]
fn fully_consumed_book_side_removed() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Bid,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    ob.create_order(
        Side::Ask,
        10,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(99),
    );

    assert!(ob.bids.is_empty());
}

#[test]
fn multiple_price_levels_remain_after_partial_sweep() {
    let mut ob = Orderbook::new("SOL".to_string());

    ob.create_order(
        Side::Ask,
        5,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    ob.create_order(
        Side::Ask,
        5,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(101),
    );

    ob.create_order(
        Side::Bid,
        6,
        Uuid::new_v4(),
        Uuid::new_v4(),
        None,
    );

    assert!(ob.asks.get(&100).is_none());

    let level_101 = ob.asks.get(&101).unwrap();

    assert_eq!(level_101.total_qty, 4);
}

#[test]
fn resting_order_keeps_original_qty() {
    let mut ob = Orderbook::new("SOL".to_string());

    let maker = Uuid::new_v4();

    ob.create_order(
        Side::Ask,
        10,
        maker,
        Uuid::new_v4(),
        Some(100),
    );

    ob.create_order(
        Side::Bid,
        3,
        Uuid::new_v4(),
        Uuid::new_v4(),
        Some(100),
    );

    let level = ob.asks.get(&100).unwrap();
    let order = &level.orders[0];

    assert_eq!(order.qty, 10);
    assert_eq!(order.filled_qty, 3);
}

}