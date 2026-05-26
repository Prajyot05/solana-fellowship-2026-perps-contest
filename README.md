# Perpetual Futures Trading System - Liquidation Assignment

## Overview

This is a perpetual futures (perps) trading system built with Rust and Actix-web. The system currently has a fully functional matching engine, balance management, and orderbook implementation. **Your assignment is to implement the liquidation logic.**

## Current System Features

The system already includes:

- **Limit order matching engine** with price-time priority (FIFO)
- **Multi-market support** with isolated threads per symbol
- **Message-passing architecture** using Tokio channels for thread-safe communication
- **HTTP API** for placing orders, checking balances, and managing positions
- **User balance management** with isolated margin per position
- **Position tracking** with entry price, bankruptcy price, and liquidation price calculation
- **Mark price updates** via HTTP endpoint

## Assignment: Implement Liquidation Logic

### What is Liquidation?

In perpetual futures trading, liquidation occurs when a trader's position loses so much value that their isolated margin is insufficient to cover losses. The system must forcibly close the position to prevent the trader from going into debt.

### Your Task

Implement the liquidation logic in `src/orderbook_thread.rs` in the `UpdateMarkPrice` message handler (around line 181). Currently, this handler only updates the mark price and has a TODO comment for liquidation.

### Requirements

Your liquidation implementation should:

1. **Detect liquidatable positions** when mark price updates:
   - For **long positions**: Liquidate if `mark_price < liquidation_price`
   - For **short positions**: Liquidate if `mark_price > liquidation_price`

2. **Match against the orderbook** (not forced closure):
   - When liquidating a **long position**: Match against existing BID orders in the orderbook (sell to close)
   - When liquidating a **short position**: Match against existing ASK orders in the orderbook (buy to cover)
   - Use the best available prices in the orderbook

3. **Update positions for all parties**:
   - Close the liquidated user's position (reduce size to 0)
   - Update counterparty positions (the orders matched against in the orderbook)
   - Use `BalanceMessage::UpdatePosition` for all position updates

4. **Return remaining margin** to the liquidated user:
   - Calculate the loss based on entry price vs liquidation price
   - Return any remaining margin to the user's balance
   - Use `BalanceMessage::ReleaseBalance` to return funds

5. **Handle partial matching**:
   - You can assume that in our tests whenever a liquidation happens, there will be orders on the book available to match against

### Available Infrastructure

You have access to:

- **`BalanceMessage::GetPositionsForSymbol { symbol }`** - Query all positions for a given symbol across all users
- **`BalanceMessage::UpdatePosition { user_id, symbol, size, entry_price, isolated_margin }`** - Update any user's position
- **`BalanceMessage::ReleaseBalance { user_id, amount }`** - Return margin to user's balance
- **Orderbook access** via `orderbook.bids` and `orderbook.asks` to match against existing orders
- **Helper function** `get_positions_for_symbol()` already implemented in orderbook_thread.rs

### Position Structure

Each position has:

- `size`: i64 (positive for long, negative for short)
- `entry_price`: u64 (average entry price)
- `bankruptcy_price`: u64 (price at which margin is exhausted)
- `liquidation_price`: Option<u64> (~10% away from bankruptcy)
- `isolated_margin`: u64 (margin allocated for this position)

### Implementation Location

File: `src/orderbook_thread.rs`
Function: `orderbook_thread()`
Handler: `OrderbookMessage::UpdateMarkPrice { symbol: _, price }`

Current code (lines 181-184):

```rust
OrderbookMessage::UpdateMarkPrice { symbol: _, price } => {
    orderbook.mark_price = price;
    // TODO: Implement liquidation logic here
    OrderbookResponse::MarkPriceUpdated
}
```

### Important Notes

- **Do not modify** the balance manager - it only handles balance/position updates
- **Do not add new message types** - use existing messages for communication
- **Use the helper function** `get_positions_for_symbol()` to query positions if need be

## Architecture

- **Orderbook Thread**: Handles order matching and liquidation per symbol
- **Balance Manager**: Manages user balances and positions
- **Market Manager**: Creates and manages multiple markets
- **HTTP Handlers**: Expose trading operations via REST API

All communication between components uses Tokio channels for thread-safe message passing.
