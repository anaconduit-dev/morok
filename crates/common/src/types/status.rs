string_enum! {
    /// `users.status`.
    pub enum UserStatus {
        Active => "active",
        Disabled => "disabled",
        Expired => "expired",
        TrafficExceeded => "traffic_exceeded",
    }
}

impl UserStatus {
    /// Only active users are present in Xray and receive real proxies.
    pub fn grants_access(&self) -> bool {
        matches!(self, UserStatus::Active)
    }
}

string_enum! {
    /// `nodes.status`.
    pub enum NodeStatus {
        /// Created, enrollment token not yet redeemed.
        Pending => "pending",
        Online => "online",
        Offline => "offline",
        Degraded => "degraded",
        /// Certificate revoked; the node can no longer connect.
        Revoked => "revoked",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access() {
        assert!(UserStatus::Active.grants_access());
        assert!(!UserStatus::TrafficExceeded.grants_access());
        assert_eq!(
            "traffic_exceeded".parse::<UserStatus>().unwrap(),
            UserStatus::TrafficExceeded
        );
    }
}
