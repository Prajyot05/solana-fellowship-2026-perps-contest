use uuid::Uuid;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub user_id: Uuid,
    pub balance: u64, // Total balance in smallest unit (e.g., cents)
    pub positions: HashMap<String, Position>, // symbol -> Position
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub symbol: String,
    pub size: i64, // Positive for long, negative for short
    pub entry_price: u64,
    pub bankruptcy_price: u64, // Price at which position loses all margin
    pub liquidation_price: Option<u64>, // Price at which position gets liquidated (~10% above bankruptcy)
    pub isolated_margin: u64, // Margin allocated for this position
}

impl User {
    pub fn new(user_id: Uuid) -> Self {
        Self {
            user_id,
            balance: 0,
            positions: HashMap::new(),
        }
    }

    pub fn add_balance(&mut self, amount: u64) {
        self.balance += amount;
    }

    pub fn subtract_balance(&mut self, amount: u64) -> Result<(), String> {
        if self.balance < amount {
            return Err("Insufficient balance".to_string());
        }
        self.balance -= amount;
        Ok(())
    }

    pub fn get_position(&mut self, symbol: &str) -> Option<&mut Position> {
        self.positions.get_mut(symbol)
    }

    pub fn update_position(&mut self, symbol: String, size: i64, entry_price: u64, isolated_margin: u64) {
        let old_size = self.positions.get(&symbol).map(|p| p.size).unwrap_or(0);
        let old_entry_price = self.positions.get(&symbol).map(|p| p.entry_price).unwrap_or(entry_price);
        
        let position = self.positions.entry(symbol.clone()).or_insert(Position {
            symbol,
            size: 0,
            entry_price,
            bankruptcy_price: entry_price,
            liquidation_price: Some(entry_price),
            isolated_margin: 0,
        });

        position.size += size;
        position.isolated_margin += isolated_margin;
        
        // Update entry price as weighted average
        if position.size != 0 {
            let old_total_value = old_entry_price as i64 * old_size.abs();
            let new_total_value = entry_price as i64 * size.abs();
            position.entry_price = ((old_total_value + new_total_value) / position.size.abs()) as u64;
            
            // Calculate bankruptcy price
            // For long: bankruptcy_price = entry_price - (isolated_margin / size)
            // For short: bankruptcy_price = entry_price + (isolated_margin / size)
            let margin_per_unit = if position.size > 0 {
                position.entry_price - (position.isolated_margin / position.size.abs() as u64)
            } else {
                position.entry_price + (position.isolated_margin / position.size.abs() as u64)
            };
            position.bankruptcy_price = margin_per_unit;
            
            // Calculate liquidation price (~10% away from bankruptcy)
            // For long: liquidate above bankruptcy, for short: liquidate below bankruptcy
            position.liquidation_price = if position.size > 0 {
                Some((position.bankruptcy_price as f64 * 1.1) as u64)
            } else {
                Some((position.bankruptcy_price as f64 * 0.9) as u64)
            };
        } else {
            // Position closed, reset prices
            position.bankruptcy_price = entry_price;
            position.liquidation_price = Some(entry_price);
        }
    }
}