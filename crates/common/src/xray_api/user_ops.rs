//! `HandlerService::AlterInbound` requests for adding/removing users at runtime.

use super::{type_urls, typed::typed_message};
use crate::error::CommonError;
use crate::proto::xray::app::proxyman::command::{
    AddUserOperation, AlterInboundRequest, RemoveUserOperation,
};
use crate::proto::xray::common::protocol::User;
use crate::proto::xray::common::serial::TypedMessage;
use crate::proto::xray::proxy::{shadowsocks, trojan, vless, vmess};
use crate::proto::xrayctl::v1::{xray_user::Credential, XrayUser};

/// Maps a cipher name to the `shadowsocks.CipherType` wire value.
fn shadowsocks_cipher(name: &str) -> Result<i32, CommonError> {
    match name.to_ascii_lowercase().as_str() {
        "aes-128-gcm" => Ok(5),
        "aes-256-gcm" => Ok(6),
        "chacha20-poly1305" | "chacha20-ietf-poly1305" => Ok(7),
        "xchacha20-poly1305" | "xchacha20-ietf-poly1305" => Ok(8),
        "none" | "plain" => Ok(9),
        other => Err(CommonError::Invalid(format!(
            "unknown shadowsocks cipher {other:?}"
        ))),
    }
}

fn build_account(user: &XrayUser) -> Result<TypedMessage, CommonError> {
    let credential = user
        .credential
        .as_ref()
        .ok_or(CommonError::MissingCredential)?;
    Ok(match credential {
        Credential::Vless(c) => typed_message(
            type_urls::VLESS_ACCOUNT,
            &vless::Account {
                id: c.id.clone(),
                flow: c.flow.clone(),
                encryption: if c.encryption.is_empty() {
                    "none".into()
                } else {
                    c.encryption.clone()
                },
            },
        ),
        Credential::Vmess(c) => typed_message(
            type_urls::VMESS_ACCOUNT,
            &vmess::Account { id: c.id.clone() },
        ),
        Credential::Trojan(c) => typed_message(
            type_urls::TROJAN_ACCOUNT,
            &trojan::Account {
                password: c.password.clone(),
            },
        ),
        Credential::Shadowsocks(c) => typed_message(
            type_urls::SHADOWSOCKS_ACCOUNT,
            &shadowsocks::Account {
                password: c.password.clone(),
                cipher_type: shadowsocks_cipher(&c.cipher)?,
            },
        ),
    })
}

fn require(value: &str, what: &str) -> Result<(), CommonError> {
    if value.is_empty() {
        Err(CommonError::Invalid(format!("{what} must not be empty")))
    } else {
        Ok(())
    }
}

/// `AddUserOperation` for `user.inbound_tag`.
pub fn add_user_request(user: &XrayUser) -> Result<AlterInboundRequest, CommonError> {
    require(&user.email, "email")?;
    require(&user.inbound_tag, "inbound_tag")?;
    let op = AddUserOperation {
        user: Some(User {
            level: user.level,
            email: user.email.clone(),
            account: Some(build_account(user)?),
        }),
    };
    Ok(AlterInboundRequest {
        tag: user.inbound_tag.clone(),
        operation: Some(typed_message(type_urls::ADD_USER_OPERATION, &op)),
    })
}

/// `RemoveUserOperation` for `email` on inbound `tag`.
pub fn remove_user_request(tag: &str, email: &str) -> Result<AlterInboundRequest, CommonError> {
    require(tag, "inbound_tag")?;
    require(email, "email")?;
    let op = RemoveUserOperation {
        email: email.to_owned(),
    };
    Ok(AlterInboundRequest {
        tag: tag.to_owned(),
        operation: Some(typed_message(type_urls::REMOVE_USER_OPERATION, &op)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::xrayctl::v1::VlessCredential;
    use prost::Message;

    fn vless_user() -> XrayUser {
        XrayUser {
            user_id: "11111111-1111-1111-1111-111111111111".into(),
            email: "u-1".into(),
            inbound_tag: "vless-reality".into(),
            level: 0,
            max_devices: 0,
            credential: Some(Credential::Vless(VlessCredential {
                id: "22222222-2222-2222-2222-222222222222".into(),
                flow: "xtls-rprx-vision".into(),
                encryption: String::new(),
            })),
        }
    }

    #[test]
    fn add_user_round_trip() {
        let req = add_user_request(&vless_user()).unwrap();
        assert_eq!(req.tag, "vless-reality");
        let op = req.operation.unwrap();
        assert_eq!(op.r#type, type_urls::ADD_USER_OPERATION);

        let add = AddUserOperation::decode(op.value.as_slice()).unwrap();
        let user = add.user.unwrap();
        assert_eq!(user.email, "u-1");
        let account = user.account.unwrap();
        assert_eq!(account.r#type, type_urls::VLESS_ACCOUNT);
        let acc = vless::Account::decode(account.value.as_slice()).unwrap();
        assert_eq!(acc.flow, "xtls-rprx-vision");
        assert_eq!(acc.encryption, "none");
    }

    #[test]
    fn remove_user() {
        let req = remove_user_request("in", "u-1").unwrap();
        let op = req.operation.unwrap();
        assert_eq!(op.r#type, type_urls::REMOVE_USER_OPERATION);
        assert_eq!(
            RemoveUserOperation::decode(op.value.as_slice())
                .unwrap()
                .email,
            "u-1"
        );
    }

    #[test]
    fn rejects_bad_input() {
        let mut u = vless_user();
        u.credential = None;
        assert!(matches!(
            add_user_request(&u),
            Err(CommonError::MissingCredential)
        ));
        assert!(remove_user_request("", "x").is_err());
        assert!(shadowsocks_cipher("rot13").is_err());
    }
}
