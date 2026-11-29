use keyringd_fido::webauthn::{
    PublicKeyCredentialCreationOptions, PublicKeyCredentialRequestOptions,
};
use keyringd_fido_client::{
    ClientDataProvider, FidoClientError, GetAssertionsResult, MakeCredentialResult,
};
use std::future::Future;

/// Perform external Passkey registration/authentication according to the Options Hints.
/// For subsequent authentication, you can target the same connected key with the USB device handle from the previous result.
pub trait PasskeyService: Send + Sync {
    fn make_credential(
        &self,
        options: PublicKeyCredentialCreationOptions,
        client_data_provider: std::sync::Arc<dyn ClientDataProvider>,
    ) -> impl Future<Output = Result<MakeCredentialResult, FidoClientError>> + Send;
    fn get_assertions(
        &self,
        options: PublicKeyCredentialRequestOptions,
        usb_device_handle: Option<keyringd_fido_client::usb::UsbHidDeviceHandle>,
        client_data_provider: std::sync::Arc<dyn ClientDataProvider>,
    ) -> impl Future<Output = Result<GetAssertionsResult, FidoClientError>> + Send;
}

impl<T: PasskeyService> PasskeyService for std::sync::Arc<T> {
    async fn make_credential(
        &self,
        options: PublicKeyCredentialCreationOptions,
        client_data_provider: std::sync::Arc<dyn ClientDataProvider>,
    ) -> Result<MakeCredentialResult, FidoClientError> {
        (**self)
            .make_credential(options, client_data_provider)
            .await
    }
    async fn get_assertions(
        &self,
        options: PublicKeyCredentialRequestOptions,
        usb_device_handle: Option<keyringd_fido_client::usb::UsbHidDeviceHandle>,
        client_data_provider: std::sync::Arc<dyn ClientDataProvider>,
    ) -> Result<GetAssertionsResult, FidoClientError> {
        (**self)
            .get_assertions(options, usb_device_handle, client_data_provider)
            .await
    }
}
