# YubiKey PIV Roaming Keys

This crate provides a blocking USB PC/SC backend for Keyringd. Desktop apps
do not enable it yet. Linux builds need the PC/SC development package
(`libpcsclite-dev` on Debian and Ubuntu).

1. Choose a reader from `list_readers()`, check `YubiKeyPiv::reader_serial`,
   and construct `YubiKeyPiv` with that reader, serial and a PIN callback.
   One instance targets one token. The backend requires firmware 5.3 or
   newer for slot metadata and holds an exclusive connection per operation.
2. For recovery, call `discover()` and have the user select a public key.
   Discovery checks the self-signed record, slot metadata and key policies.
   The record is a discovery aid. Compare the SSH public key with the trusted
   CA when recovering access to an existing server.
3. For creation, first confirm that the owner can repurpose retired key
   management slots and that the SSH server accepts the chosen CA algorithm.
   Call `create_in_retired_slot` with P-256 or P-384 and either an explicit
   management key or `None` for a PIN-protected management key. The backend
   checks both key metadata and certificate object absence before generation.
   It requires a PIN and touch for every signature.
4. Inject the backend into `KeyringdApplication::new_with_piv` and pass the
   selected `PivKey` to `setup_piv_profile`. Core verifies the CA signature
   before committing the new Device Key. Profile storage contains the slot,
   algorithm and public key alongside the `piv` type tag.

Key generation and profile setup are separate. If communication fails during
generation or certificate storage, inspect the reported slot before retrying.
A key without its discovery record stays occupied and cannot be discovered
automatically. Removing a profile leaves the YubiKey untouched.
