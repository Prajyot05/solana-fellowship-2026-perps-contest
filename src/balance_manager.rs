use std::collections::HashMap;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::models::{
    messaging::{BalanceMessage, BalanceResponse},
    user::User,
};

pub async fn balance_manager(mut receiver: mpsc::Receiver<(BalanceMessage, oneshot::Sender<BalanceResponse>)>) {
    let mut users: HashMap<Uuid, User> = HashMap::new();

    while let Some((message, response_sender)) = receiver.recv().await {
        let response = match message {
            BalanceMessage::Onramp { user_id, amount } => {
                let user = users.entry(user_id).or_insert_with(|| User::new(user_id));
                user.add_balance(amount);
                BalanceResponse::Success { balance: user.balance }
            }
            BalanceMessage::CheckBalance { user_id, amount } => {
                if let Some(user) = users.get(&user_id) {
                    if user.balance >= amount {
                        BalanceResponse::Success { balance: user.balance }
                    } else {
                        BalanceResponse::InsufficientFunds
                    }
                } else {
                    BalanceResponse::InsufficientFunds
                }
            }
            BalanceMessage::ReserveBalance { user_id, amount } => {
                if let Some(user) = users.get_mut(&user_id) {
                    if let Ok(()) = user.subtract_balance(amount) {
                        BalanceResponse::Success { balance: user.balance }
                    } else {
                        BalanceResponse::InsufficientFunds
                    }
                } else {
                    BalanceResponse::InsufficientFunds
                }
            }
            BalanceMessage::ReleaseBalance { user_id, amount } => {
                if let Some(user) = users.get_mut(&user_id) {
                    user.add_balance(amount);
                    BalanceResponse::Success { balance: user.balance }
                } else {
                    BalanceResponse::Error { message: "User not found".to_string() }
                }
            }
            BalanceMessage::GetBalance { user_id } => {
                if let Some(user) = users.get(&user_id) {
                    BalanceResponse::Balance { amount: user.balance }
                } else {
                    BalanceResponse::Balance { amount: 0 }
                }
            }
            BalanceMessage::UpdatePosition { user_id, symbol, size, entry_price, isolated_margin } => {
                let user = users.entry(user_id).or_insert_with(|| User::new(user_id));
                user.update_position(symbol, size, entry_price, isolated_margin);
                BalanceResponse::PositionUpdated
            }
            BalanceMessage::GetPosition { user_id, symbol } => {
                if let Some(user) = users.get(&user_id) {
                    let position = user.positions.get(&symbol).cloned();
                    BalanceResponse::PositionInfo { position }
                } else {
                    BalanceResponse::PositionInfo { position: None }
                }
            }
            BalanceMessage::GetPositionsForSymbol { symbol } => {
                let positions: Vec<(Uuid, crate::models::user::Position)> = users.iter()
                    .filter_map(|(user_id, user)| {
                        user.positions.get(&symbol).map(|position| (*user_id, position.clone()))
                    })
                    .collect();
                BalanceResponse::PositionsForSymbol { positions }
            }
        };

        let _ = response_sender.send(response);
    }
}