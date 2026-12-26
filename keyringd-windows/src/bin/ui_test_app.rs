fn main() -> anyhow::Result<()> {
    // SAFETY: environment mutation is thread-safe on Windows.
    unsafe { std::env::set_var("RUST_LIB_BACKTRACE", "1") };
    if let Ok(reader) = std::env::var("KEYRINGD_UI_TEST_PIV_READER") {
        let address = reader.parse()?;
        keyringd_piv::PivClient::install_test_reader(move || {
            let connection = keyringd_test_usbip::UsbIpCcidConnection::open(address)
                .map_err(|e| keyringd_piv::PivError::Backend(e.into()))?;
            Ok(Box::new(connection))
        });
    }
    keyringd_windows::run_ui_test_app()
}
