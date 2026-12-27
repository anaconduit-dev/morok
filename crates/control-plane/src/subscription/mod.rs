//! Subscription engine behind `/s/{sub_token}`: client detection, share links, Mihomo / sing-box
//! configs, the HTML landing page and the response headers.

pub mod detect;
pub mod encode;
pub mod headers;
pub mod html;
pub mod mihomo;
pub mod model;
pub mod response;
pub mod singbox;
pub mod uri;
