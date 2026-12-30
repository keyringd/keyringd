//! Test-only PIV card. Persistent objects belong to the card, authentication
//! state belongs to one powered session. Only commands used by Keyringd are modeled.
mod card;
mod ccid;
mod slot_key;
mod virtual_piv_reader;
mod virtual_yubikey;
pub use card::Card;
pub use virtual_piv_reader::VirtualPivReader;
pub use virtual_yubikey::VirtualYubiKey;
