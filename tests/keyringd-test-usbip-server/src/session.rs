/// Return None for an IN transfer waiting for data. The server retries it after
/// writes or on a timer, and owns cancellation. Implementations must not block.
pub trait Session: Send {
    fn transfer(
        &mut self,
        endpoint: u8,
        setup: [u8; 8],
        data: &[u8],
        length: usize,
    ) -> anyhow::Result<Option<Vec<u8>>>;
}
