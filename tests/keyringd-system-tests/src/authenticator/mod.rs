#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

mod approval_mode;
mod authenticator_control;
mod authenticators;
mod hybrid_phone;
mod usb_connection;
mod usb_security_key;
pub use approval_mode::ApprovalMode;
pub use authenticator_control::AuthenticatorControl;
pub use authenticators::Authenticators;
pub use hybrid_phone::HybridPhone;
#[cfg(target_os = "linux")]
pub use linux::PivReader;
pub(crate) use usb_connection::UsbConnection;
pub use usb_security_key::UsbSecurityKey;
#[cfg(not(target_os = "linux"))]
mod piv_reader;
#[cfg(not(target_os = "linux"))]
pub use piv_reader::PivReader;
