//! Test-only PIV card. Persistent objects belong to the card, authentication
//! state belongs to one powered session. Only commands used by Keyringd are modeled.
mod card;
mod slot_key;
pub use card::Card;
