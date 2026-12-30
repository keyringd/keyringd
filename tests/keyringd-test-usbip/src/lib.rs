//! Virtual AuthenticatorServer support and userspace USB/IP HID and CCID adapters.
//!
//! Entry points:
//! - [`authenticator_server::build::AuthenticatorServerBuild::prepare`]: prepare the JAR.
//! - [`authenticator_server::certificate::HybridTestCertificate::generate`]: prepare TLS material.
//! - [`authenticator_server::manager::AuthenticatorServerManager::start`]: start an owned server.
//! - [`authenticator_server::client::AuthenticatorServerClient::new`]: connect to an existing server.
//! - [`hid::UsbIpHidBackend::new`]: create a FIDO HID backend.
//!
//! - [`authenticator_server`]: server lifecycle, HTTP client, and certificates.
//! - [`hid`]: USB/IP HID communication for FIDO clients.
//!
//! Runners compose these modules. The HID backend depends only on USB/IP
//! endpoints and does not depend on the server manager or HTTP client.
pub mod authenticator_server;
#[cfg(feature = "test-support")]
pub mod ccid;
pub mod hid;
mod usbip;
pub use usbip::UsbIpError;

#[cfg(target_os = "linux")]
mod usb_ip_target;
#[cfg(target_os = "linux")]
pub use usb_ip_target::UsbIpTarget;
