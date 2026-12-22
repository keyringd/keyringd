pub(crate) fn roaming_key_display_name(created_at: std::time::SystemTime) -> String {
    let utc = time::OffsetDateTime::from(created_at);
    let local = time::UtcOffset::local_offset_at(utc).map_or(utc, |offset| utc.to_offset(offset));
    let timestamp = local
        .format(time::macros::format_description!(
            "[year]-[month]-[day] [hour]:[minute]:[second]"
        ))
        .expect("the Roaming Key timestamp format must be valid");
    format!("Keyringd — {timestamp}")
}
