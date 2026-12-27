use crate::proto::xray::common::serial::TypedMessage;
use prost::Message;

/// Wraps `msg` into an Xray `TypedMessage`.
pub fn typed_message<M: Message>(type_name: &str, msg: &M) -> TypedMessage {
    TypedMessage {
        r#type: type_name.to_owned(),
        value: msg.encode_to_vec(),
    }
}
