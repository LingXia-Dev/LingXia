mod actions;
pub(crate) mod guest_prompt;
mod info;
mod network;
mod permission;
mod region;
mod wifi;

pub(crate) use permission::unanswered_is_default;
use rong::{JSContext, JSResult};

pub fn init(ctx: &JSContext) -> JSResult<()> {
    info::init(ctx)?;
    actions::init(ctx)?;
    network::init(ctx)?;
    permission::init(ctx)?;
    wifi::init(ctx)?;
    Ok(())
}
