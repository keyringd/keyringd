# keyringd-piv

This crate supports USB YubiKeys running firmware 5.3 or later.

- `PivDevice` identifies a device. Listing devices briefly opens each one to
  read its serial number, then releases the connection.
- `device.use_session(...)` opens an exclusive connection, checks the serial
  number and lends a `PivDeviceSession` to the closure. Use the session to
  list keys, create a key or sign a message. The connection closes when
  the closure returns, even on error.

Calls block while waiting for the card, PIN entry or touch. Run them off
the UI thread and keep the closure short.

On Linux, install PC/SC development files (`libpcsclite-dev` on Debian and
Ubuntu) to build the crate. The PC/SC service and a USB CCID driver are
needed at runtime.

Use `PivDevice::find_creation_device()` to check enrollment availability.
For recovery across all connected devices call `PivDevice::list_keys()`.
`PivDevice::sign()` searches for the matching key before prompting.

## Select a YubiKey and list its keys

`PivDevice::list_devices()` lists connected USB YubiKeys. It returns an
error if a matching device cannot be inspected. This example requires
exactly one YubiKey. Neither listing devices nor listing keys requires a PIN.

```rust,no_run
use anyhow::{Result, ensure};
use keyringd_piv::{PivDevice, PivPublicKey};

fn list_keys_on_single_device() -> Result<(PivDevice, Vec<(PivPublicKey, std::time::SystemTime)>)> {
    let mut devices = PivDevice::list_devices()?;
    ensure!(devices.len() == 1, "Connect exactly one YubiKey");
    let yubikey = devices.remove(0);
    let keys = yubikey.use_session(|session| session.list_keys())?;
    Ok((yubikey, keys))
}
```

`list_keys()` returns Keyringd public keys paired with their creation times. It checks each slot’s self-signed
X.509 certificate, metadata and key policies.
For recovery, compare the selected public key with the CA trusted
by the SSH server. Store the public key bytes from `key.as_bytes()` and
restore them with `PivPublicKey::new(bytes)?`. Slot numbers can vary between
devices.

## Sign with a known key

Pass the original message and a `PivInteractionHandler` that requests the existing PIN.
If the device has changed or the requested key is missing, the operation
returns an error without asking for a PIN.

```rust,no_run
use anyhow::Result;
use keyringd_piv::{PivDevice, PivInteractionHandler, PivPublicKey, PivSignature};

fn sign(
    yubikey: &PivDevice,
    key: &PivPublicKey,
    message: &[u8],
    handler: &dyn PivInteractionHandler,
) -> Result<PivSignature> {
    let signature = yubikey.use_session(|session| session.sign(key, message, handler))?;
    key.verify(message, &signature)?;
    Ok(signature)
}
```

The session decodes the DER signature. Verify it with the expected public key
before SSH encoding. A PIN prompt can return `PivError::Cancelled` to abort signing.

## Create a key

Get the owner's permission to use a retired key management slot first.
The crate selects a slot only if both its private key and certificate are
absent. Choose `EccP256` or `EccP384` according to the server's requirements.

```rust,no_run
use keyringd_piv::{PivDevice, PivError, PivKeyAlgorithm, PivInteractionHandler, PivPublicKey};

fn create_key(
    yubikey: &PivDevice,
    handler: &dyn PivInteractionHandler,
) -> Result<PivPublicKey, PivError> {
    yubikey.use_session(|session| {
        session.create_key(PivKeyAlgorithm::EccP256, handler, || Ok(()))
    })
}
```

Each call to `create_key` or `sign` has one `OperationId`, even when signing
searches multiple devices. Both `PinInteraction` and `NewPinInteraction` expose
an `InteractionId` via `id()`. Use the full ID to match a response to its prompt.
The sequence starts at one for each operation.

Implement `PivInteractionHandler::request_pin` to return an existing `PivPin`.
When all shared credentials are at their factory defaults, `create_key` calls
`request_new_pin` instead. Explain the changes to the PIN, PUK and management
key, obtain the owner's consent and validate the confirmed PIN with
`NewPivPin::new`. Return `PivError::Cancelled` to decline. The final callback
checks for cancellation before changing credentials and generating a key.
A separately managed key cannot be entered or overwritten.
Listing keys and signing do not require management authentication.
If communication fails during generation or certificate storage, inspect
the reported slot before retrying. A key without its certificate occupies
the slot but cannot be discovered.
