use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use keyringd_fido::webauthn::LargeBlobOutput;
use keyringd_fido::webauthn::{
    AuthenticationExtensionsClientOutputs, AuthenticatorAttachment,
    AuthenticatorAttestationResponse, PublicKeyCredential, PublicKeyCredentialType,
};

/// WebAuthn registration result and an optional handle for targeting the same connected USB key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MakeCredentialResult {
    usb_device_handle: Option<crate::usb::UsbHidDeviceHandle>,
    credential: PublicKeyCredential<AuthenticatorAttestationResponse>,
}

impl MakeCredentialResult {
    pub(crate) fn with_large_blob(mut self, output: LargeBlobOutput) -> Self {
        let extensions = self
            .credential
            .client_extension_results()
            .clone()
            .with_large_blob(output);
        self.credential = self.credential.with_client_extension_results(extensions);
        self
    }
    pub fn new(
        raw_id: Vec<u8>,
        response: AuthenticatorAttestationResponse,
        authenticator_attachment: Option<AuthenticatorAttachment>,
        client_extension_results: AuthenticationExtensionsClientOutputs,
    ) -> Self {
        Self {
            usb_device_handle: None,
            credential: PublicKeyCredential::new(
                URL_SAFE_NO_PAD.encode(&raw_id),
                PublicKeyCredentialType::PublicKey,
                raw_id,
                response,
                authenticator_attachment,
                client_extension_results,
            ),
        }
    }

    /// A backend-defined handle for targeting the same currently connected USB key in a subsequent operation.
    pub fn usb_device_handle(&self) -> Option<&crate::usb::UsbHidDeviceHandle> {
        self.usb_device_handle.as_ref()
    }

    pub(crate) fn with_usb_device_handle(
        mut self,
        handle: Option<crate::usb::UsbHidDeviceHandle>,
    ) -> Self {
        self.usb_device_handle = handle;
        self
    }

    pub fn credential(&self) -> &PublicKeyCredential<AuthenticatorAttestationResponse> {
        &self.credential
    }
}
