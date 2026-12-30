# keyringd-piv

This crate supports USB YubiKeys running firmware 5.3 or later.

- `SystemPivClient.scan_devices()` returns a `PivDeviceScanResult` with available
  devices and counts of disabled, unsupported and unavailable keys.
- The PivClient trait defines discovery. SystemPivClient uses PC/SC and FIDO HID.
  Other clients can call PivDevice::probe with a PivReader to identify each device.
- `PivDevice` identifies one device. Scanning briefly opens each reader to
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

## Select a YubiKey and list its keys

This example requires exactly one YubiKey. Neither scanning devices nor listing
keys requires a PIN.

```rust,no_run
use anyhow::{Result, bail};
use keyringd_piv::{PivClient, PivPublicKey, SystemPivClient};

fn list_keys_on_single_device() -> Result<Vec<(PivPublicKey, std::time::SystemTime)>> {
    let scan = SystemPivClient.scan_devices()?;
    let (1, [yubikey]) = (scan.device_count(), scan.devices.as_slice()) else {
        bail!("Connect exactly one YubiKey with PIV enabled");
    };
    let keys = yubikey.use_session(|session| session.list_keys())?;
    Ok(keys)
}
```

`list_keys()` returns Keyringd public keys paired with their creation times. It checks each slot’s self-signed
X.509 certificate, metadata and key policies.
For recovery, compare the selected public key with the CA trusted
by the SSH server. Store the public key bytes from `key.as_bytes()` and
restore them with `PivPublicKey::new(bytes)?`. Slot numbers can vary between
devices.

## Sign with a known key

`sign` locates the slot by public key before asking the handler for a PIN.
If the key is absent, it returns `PivError::KeyNotFound` without prompting.

```rust,no_run
use anyhow::Result;
use keyringd_piv::{PivDevice, PivInteractionHandler, PivPublicKey, PivSignature};
use tokio_util::sync::CancellationToken;

fn sign(
    yubikey: &PivDevice,
    key: &PivPublicKey,
    message: &[u8],
    handler: &dyn PivInteractionHandler,
    cancellation: &CancellationToken,
) -> Result<PivSignature> {
    let signature = yubikey.use_session(|session| {
        session.sign(key, message, handler, cancellation)
    })?;
    key.verify(message, &signature)?;
    Ok(signature)
}
```

`sign` verifies the PIN and signs in the resolved slot without scanning again.
Verify the decoded signature with the expected public key
before SSH encoding. A PIN prompt can return `PivError::Cancelled` to abort signing.

## Create a key

Get the owner's permission to use a retired key management slot first.
The crate selects a slot only if both its private key and certificate are
absent. Choose `EccP256` or `EccP384` according to the server's requirements.
Choose the target device before opening the session.

```rust,no_run
use keyringd_piv::{PivDevice, PivError, PivKeyAlgorithm, PivInteractionHandler, PivPublicKey};
use tokio_util::sync::CancellationToken;

fn create_key(
    yubikey: &PivDevice,
    handler: &dyn PivInteractionHandler,
    cancellation: &CancellationToken,
) -> Result<PivPublicKey, PivError> {
    yubikey.use_session(|session| {
        session.create_key(PivKeyAlgorithm::EccP256, handler, cancellation)
    })
}
```

Key creation uses one `OperationId` including any setup and PIN prompts.
Signing has its own `OperationId`. A probe that finds
no matching key does not start a signing operation. Both `PinInteraction` and `NewPinInteraction` expose
an `InteractionId` via `id()`. Use the full ID to match a response to its prompt.
The sequence starts at one for each operation.

Implement `PivInteractionHandler::request_pin` to return an existing `PivPin`.
`create_key` checks for a free slot first. If the PIN, PUK and management key
all have factory values, it requests consent for setup and uses the new PIN
for certificate signing within that operation. Otherwise it requests the existing PIN.
When handling `request_new_pin`, explain the changes to the PIN, PUK and management
key and obtain the owner's consent. Before returning a `PivPin`, validate that
the confirmed value is suitable for both PIN and PUK. Keyringd requires 6–8
printable ASCII characters and rejects both factory defaults.
Return `PivError::Cancelled` to decline. Operations check the cancellation token
before and after each prompt and before changing credentials or generating a key.
Once credential changes begin, setup finishes the update before honoring cancellation.
A separately managed key cannot be entered or overwritten.
Listing keys and signing do not require management authentication.
If communication fails during generation or certificate storage, inspect
the reported slot before retrying. A key without its certificate occupies
the slot but cannot be discovered.
