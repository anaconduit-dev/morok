//! `TypedMessage.type` strings expected by Xray-core.

pub const ADD_USER_OPERATION: &str = "xray.app.proxyman.command.AddUserOperation";
pub const REMOVE_USER_OPERATION: &str = "xray.app.proxyman.command.RemoveUserOperation";
pub const VLESS_ACCOUNT: &str = "xray.proxy.vless.Account";
pub const VMESS_ACCOUNT: &str = "xray.proxy.vmess.Account";
pub const TROJAN_ACCOUNT: &str = "xray.proxy.trojan.Account";
pub const SHADOWSOCKS_ACCOUNT: &str = "xray.proxy.shadowsocks.Account";
