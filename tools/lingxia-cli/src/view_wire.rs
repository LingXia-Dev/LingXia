/// Read the generated protocol constants for the CLI build and native host checks.
pub fn parse(source: &str) -> Option<(u32, &str)> {
    let constant = |name: &str| {
        let prefix = format!("pub const {name}: ");
        source
            .lines()
            .find_map(|line| line.trim().strip_prefix(&prefix))
            .and_then(|rest| rest.split_once('='))
            .map(|(_, value)| value.trim().trim_end_matches(';').trim())
    };
    let abi = constant("VIEW_ABI")?.parse().ok()?;
    let hash = constant("VIEW_CONTRACT")?
        .strip_prefix('"')?
        .strip_suffix('"')?;
    (!hash.is_empty()).then_some((abi, hash))
}
