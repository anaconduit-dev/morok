use super::{
    state::{set_state, KEY_SEQ},
    Store,
};
use anyhow::{anyhow, Result};
use prost::Message;
use sqlx::{Row, SqliteConnection};
use xray_common::proto::xrayctl::v1::{DeltaOp, XrayUser};

async fn upsert(conn: &mut SqliteConnection, user: &XrayUser) -> Result<()> {
    sqlx::query(
        "INSERT INTO users (inbound_tag, email, data) VALUES (?, ?, ?) \
         ON CONFLICT(inbound_tag, email) DO UPDATE SET data = excluded.data",
    )
    .bind(&user.inbound_tag)
    .bind(&user.email)
    .bind(user.encode_to_vec())
    .execute(conn)
    .await?;
    Ok(())
}

async fn remove(conn: &mut SqliteConnection, tag: &str, email: &str) -> Result<()> {
    sqlx::query("DELETE FROM users WHERE inbound_tag = ? AND email = ?")
        .bind(tag)
        .bind(email)
        .execute(conn)
        .await?;
    Ok(())
}

impl Store {
    pub async fn list_users(&self) -> Result<Vec<XrayUser>> {
        let rows = sqlx::query("SELECT data FROM users ORDER BY inbound_tag, email")
            .fetch_all(&self.pool)
            .await?;
        let mut users = Vec::with_capacity(rows.len());
        for row in rows {
            let data: Vec<u8> = row.try_get("data")?;
            users.push(XrayUser::decode(data.as_slice())?);
        }
        Ok(users)
    }

    /// Applies one delta and records its sequence id in a single transaction.
    pub async fn apply_delta(&self, seq: u64, op: DeltaOp, user: &XrayUser) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        match op {
            DeltaOp::Add | DeltaOp::Upsert => upsert(&mut tx, user).await?,
            DeltaOp::Remove => remove(&mut tx, &user.inbound_tag, &user.email).await?,
            DeltaOp::Unspecified => return Err(anyhow!("unspecified delta op")),
        }
        set_state(&mut tx, KEY_SEQ, &seq.to_string()).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Replaces the whole user set (FullUserSync) and sets the sequence id.
    pub async fn replace_users(&self, users: &[XrayUser], seq: u64) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM users").execute(&mut *tx).await?;
        for user in users {
            upsert(&mut tx, user).await?;
        }
        set_state(&mut tx, KEY_SEQ, &seq.to_string()).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xray_common::proto::xrayctl::v1::{xray_user::Credential, VmessCredential};

    fn user(tag: &str, email: &str) -> XrayUser {
        XrayUser {
            user_id: "id".into(),
            email: email.into(),
            inbound_tag: tag.into(),
            level: 0,
            max_devices: 0,
            credential: Some(Credential::Vmess(VmessCredential { id: "x".into() })),
        }
    }

    #[tokio::test]
    async fn delta_and_replace() {
        let store = Store::open_memory().await.unwrap();
        assert_eq!(store.last_sequence_id().await.unwrap(), 0);

        store
            .apply_delta(1, DeltaOp::Add, &user("in", "a"))
            .await
            .unwrap();
        store
            .apply_delta(2, DeltaOp::Upsert, &user("in", "b"))
            .await
            .unwrap();
        assert_eq!(store.list_users().await.unwrap().len(), 2);
        assert_eq!(store.last_sequence_id().await.unwrap(), 2);

        store
            .apply_delta(3, DeltaOp::Remove, &user("in", "a"))
            .await
            .unwrap();
        let left = store.list_users().await.unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].email, "b");

        store
            .replace_users(&[user("x", "c"), user("x", "d")], 10)
            .await
            .unwrap();
        assert_eq!(store.list_users().await.unwrap().len(), 2);
        assert_eq!(store.last_sequence_id().await.unwrap(), 10);

        assert!(store
            .apply_delta(11, DeltaOp::Unspecified, &user("x", "c"))
            .await
            .is_err());
        assert_eq!(store.last_sequence_id().await.unwrap(), 10);
    }

    #[tokio::test]
    async fn config_state_round_trip() {
        let store = Store::open_memory().await.unwrap();
        assert_eq!(store.config_state().await.unwrap(), (0, String::new()));
        store.set_config_state(7, "abc").await.unwrap();
        assert_eq!(store.config_state().await.unwrap(), (7, "abc".to_owned()));
    }
}
