//! Database-backed test. Runs only when `TEST_DATABASE_URL` points at a throwaway PostgreSQL
//! database; otherwise it is skipped. All rows use random names and are cleaned up.

use crate::{
    crypto::{
        keygen, random,
        secretbox::{SecretBox, AAD_USER_SECRET},
    },
    db,
    hub::NodeHub,
    repo::{self, topology},
    service::{config_publish::ConfigPublisher, node_lifecycle, traffic_ingest},
};
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;
use xray_common::{
    hashing::sha256_hex,
    proto::xrayctl::v1::{TrafficBatch, TrafficEntry},
    types::inbound_settings::{RealitySettings, StreamSecurity},
};

async fn add_inbound(pool: &PgPool, secrets: &SecretBox, node_id: Uuid, tag: &str) -> Uuid {
    let kp = keygen::x25519_keypair().unwrap();
    let mut security = StreamSecurity::Reality(RealitySettings {
        dest: "www.example.com:443".into(),
        server_names: vec!["www.example.com".into()],
        private_key: kp.private_key,
        public_key: None,
        short_ids: vec!["ab12".into()],
        fingerprint: "chrome".into(),
        spider_x: None,
    });
    topology::seal_security(secrets, &mut security).unwrap();
    sqlx::query_scalar(
        "INSERT INTO node_inbounds (node_id, tag, protocol, listen_port, transport, security, public_host, public_port) \
         VALUES ($1, $2, 'vless', 443, $3, $4, 'node.test', 443) RETURNING id",
    )
    .bind(node_id)
    .bind(tag)
    .bind(json!({ "kind": "tcp" }))
    .bind(serde_json::to_value(&security).unwrap())
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn database_flow() {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };
    let pool = db::connect(&url).await.unwrap();
    db::migrate(&pool).await.unwrap();
    let secrets = Arc::new(SecretBox::new(&[5; 32]).unwrap());
    let publisher = ConfigPublisher::new(pool.clone(), secrets.clone(), Arc::new(NodeHub::new()));
    let sfx = random::hex_string(4).unwrap();

    // --- nodes, tokens, revocation
    let node_a = node_lifecycle::create_node(&pool, "test", &format!("a-{sfx}"), 2.0)
        .await
        .unwrap();
    let node_b = node_lifecycle::create_node(&pool, "test", &format!("b-{sfx}"), 1.0)
        .await
        .unwrap();
    let t1 = node_lifecycle::new_enrollment_token(&pool, "test", node_a, 10)
        .await
        .unwrap();
    let t2 = node_lifecycle::new_enrollment_token(&pool, "test", node_a, 10)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(
        repo::nodes::lock_valid_token(&mut tx, &sha256_hex(t1.as_bytes()))
            .await
            .unwrap()
            .is_none(),
        "old token must be invalidated"
    );
    let found = repo::nodes::lock_valid_token(&mut tx, &sha256_hex(t2.as_bytes()))
        .await
        .unwrap();
    assert_eq!(found.map(|f| f.1), Some(node_a));
    tx.rollback().await.unwrap();

    // --- topology -> compiled config -> revisions
    let inbound_a = add_inbound(&pool, &secrets, node_a, "vless-reality").await;
    let inbound_b = add_inbound(&pool, &secrets, node_b, "relay-in").await;
    let first = publisher.publish_node(node_a).await.unwrap();
    assert!(first.changed && first.revision == 1);
    let again = publisher.publish_node(node_a).await.unwrap();
    assert!(
        !again.changed && again.revision == 1,
        "same content must not create a revision"
    );
    let stored = repo::nodes::latest_config(&pool, node_a)
        .await
        .unwrap()
        .unwrap();
    assert!(stored.config_json.contains("vless-reality"));
    assert!(
        !stored.config_json.contains("enc:v1:"),
        "secrets must be decrypted in the compiled config"
    );
    assert_eq!(stored.sha256, sha256_hex(stored.config_json.as_bytes()));

    // --- users and access
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO access_groups (name) VALUES ($1) RETURNING id")
            .bind(format!("g-{sfx}"))
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO access_group_inbounds (group_id, inbound_id) VALUES ($1, $2)")
        .bind(group)
        .bind(inbound_a)
        .execute(&pool)
        .await
        .unwrap();
    let (user_id, email): (Uuid, String) = sqlx::query_as(
        "INSERT INTO users (username, credential_secret, sub_token) VALUES ($1, $2, $3) RETURNING id, xray_email",
    )
    .bind(format!("u-{sfx}"))
    .bind(secrets.seal_str("pw", AAD_USER_SECRET).unwrap())
    .bind(keygen::sub_token().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO user_access_groups (user_id, group_id) VALUES ($1, $2)")
        .bind(user_id)
        .bind(group)
        .execute(&pool)
        .await
        .unwrap();
    let users = repo::users::load_node_users(&pool, &secrets, node_a)
        .await
        .unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].email, email);
    let seq = repo::nodes::next_user_sequence(&pool, node_a)
        .await
        .unwrap();
    assert_eq!(seq.0, 1);
    assert_eq!(
        repo::nodes::next_user_sequence(&pool, node_a)
            .await
            .unwrap()
            .0,
        2
    );

    // --- traffic: multiplier 2.0, dedupe, limit
    let batch = |id: u64, start: i64| TrafficBatch {
        batch_id: id,
        entries: vec![TrafficEntry {
            email: email.clone(),
            uplink_bytes: 100,
            downlink_bytes: 50,
            window_start_unix: start,
            window_end_unix: start + 10,
        }],
    };
    assert!(traffic_ingest::ingest(&pool, node_a, &batch(1, 1000))
        .await
        .unwrap()
        .is_empty());
    assert!(traffic_ingest::ingest(&pool, node_a, &batch(1, 1000))
        .await
        .unwrap()
        .is_empty());
    let used: i64 = sqlx::query_scalar("SELECT used_bytes FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(used, 300, "(100+50)*2.0, duplicate batch ignored");

    sqlx::query("UPDATE users SET traffic_limit_bytes = 400 WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    let exceeded = traffic_ingest::ingest(&pool, node_a, &batch(2, 2000))
        .await
        .unwrap();
    assert_eq!(exceeded, vec![user_id]);
    let status: String = sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "traffic_exceeded");
    assert!(repo::users::load_node_users(&pool, &secrets, node_a)
        .await
        .unwrap()
        .is_empty());
    let daily: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(billed_bytes), 0)::bigint FROM node_user_traffic_daily WHERE user_id = $1")
        .bind(user_id).fetch_one(&pool).await.unwrap();
    assert_eq!(daily, 600);

    // --- cascade cycle protection
    let auth = json!({ "id": "11111111-1111-1111-1111-111111111111" });
    for (owner, target, tag) in [(node_a, inbound_b, "to-b"), (node_b, inbound_a, "to-a")] {
        sqlx::query("INSERT INTO node_outbounds (node_id, tag, kind, settings, target_inbound_id) VALUES ($1, $2, 'cascade', $3, $4)")
            .bind(owner).bind(tag).bind(&auth).bind(target).execute(&pool).await.unwrap();
    }
    let err = publisher.check_no_cycles().await.unwrap_err().to_string();
    assert!(err.contains("cycle"), "unexpected error: {err}");

    // --- revocation
    node_lifecycle::revoke_node_cert(&pool, &NodeHub::new(), "test", node_a)
        .await
        .unwrap();
    assert!(
        repo::nodes::auth_info(&pool, node_a)
            .await
            .unwrap()
            .unwrap()
            .is_cert_revoked
    );

    // --- cleanup (outbounds first: target_inbound_id is ON DELETE RESTRICT)
    sqlx::query("DELETE FROM node_outbounds WHERE node_id = ANY($1)")
        .bind(vec![node_a, node_b])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM nodes WHERE id = ANY($1)")
        .bind(vec![node_a, node_b])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM access_groups WHERE id = $1")
        .bind(group)
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn subscription_flow() {
    use crate::subscription::{
        detect,
        response::{self, RenderInput},
    };
    use xray_common::types::{inbound_settings::StreamSecurity as Sec, ClientFormat};

    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };
    let pool = db::connect(&url).await.unwrap();
    db::migrate(&pool).await.unwrap();
    let secrets = Arc::new(SecretBox::new(&[6; 32]).unwrap());
    let sfx = random::hex_string(4).unwrap();

    let node = node_lifecycle::create_node(&pool, "test", &format!("sub-{sfx}"), 1.0)
        .await
        .unwrap();
    let inbound = add_inbound(&pool, &secrets, node, "vless-reality").await;
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO access_groups (name) VALUES ($1) RETURNING id")
            .bind(format!("sg-{sfx}"))
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO access_group_inbounds (group_id, inbound_id) VALUES ($1, $2)")
        .bind(group)
        .bind(inbound)
        .execute(&pool)
        .await
        .unwrap();
    let token = keygen::sub_token().unwrap();
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, credential_secret, sub_token) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(format!("su-{sfx}"))
    .bind(secrets.seal_str("pw", AAD_USER_SECRET).unwrap())
    .bind(&token)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO user_access_groups (user_id, group_id) VALUES ($1, $2)")
        .bind(user_id)
        .bind(group)
        .execute(&pool)
        .await
        .unwrap();

    // lookup by token, unknown token
    let user = repo::subscription::find_user_by_token(&pool, &token)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(user.id, user_id);
    assert!(
        repo::subscription::find_user_by_token(&pool, "no-such-token-0123456789")
            .await
            .unwrap()
            .is_none()
    );

    // servers: client view only, no server secrets
    let proxies = repo::subscription::load_proxies(&pool, &secrets, &user)
        .await
        .unwrap();
    assert_eq!(proxies.len(), 1);
    assert_eq!(proxies[0].host, "node.test");
    match &proxies[0].security {
        Sec::Reality(r) => {
            assert!(r.private_key.is_empty());
            assert!(r.public_key.is_some());
        }
        _ => panic!("expected reality"),
    }

    // User-Agent rule beats auto-detection
    let pattern = format!("zzclient-{sfx}");
    sqlx::query("INSERT INTO subscription_ua_rules (priority, match_kind, pattern, format) VALUES (-10, 'contains', $1, 'mihomo')")
        .bind(&pattern)
        .execute(&pool)
        .await
        .unwrap();
    let rules = repo::subscription::load_ua_rules(&pool).await.unwrap();
    let ua = format!("ZZClient-{sfx}/1.0");
    assert_eq!(
        detect::first_matching(&rules, &ua).map(|r| r.format),
        Some(ClientFormat::Mihomo)
    );
    assert_eq!(
        detect::detect_format(&ua, ""),
        ClientFormat::Base64Uri,
        "without the rule it would be a plain list"
    );

    // rendering: active user gets a vless link, an expired one an empty profile
    let settings = repo::subscription::load_settings(&pool).await.unwrap();
    let render_uri = |u: &crate::subscription::model::SubUser,
                      p: &[crate::subscription::model::Proxy]| {
        response::render(&RenderInput {
            user: u,
            proxies: p,
            settings: &settings,
            rule: None,
            format: ClientFormat::Base64Uri,
            sub_url: "https://sub.test/s/x",
            now: chrono::Utc::now(),
        })
    };
    let body =
        String::from_utf8(crate::crypto::b64::decode(&render_uri(&user, &proxies).body).unwrap())
            .unwrap();
    assert!(body.starts_with("vless://"), "unexpected body: {body}");

    sqlx::query("UPDATE users SET status = 'expired' WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    let expired = repo::subscription::find_user_by_token(&pool, &token)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(render_uri(&expired, &proxies).body, "");

    // log + prune
    repo::subscription::log_access(
        &pool,
        Some(user_id),
        &token[..6],
        "203.0.113.9",
        "test",
        Some("base64_uri"),
        200,
    )
    .await;
    repo::subscription::prune_logs(&pool, 3650).await.unwrap();

    // cleanup
    sqlx::query("DELETE FROM subscription_ua_rules WHERE pattern = $1")
        .bind(&pattern)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM nodes WHERE id = $1")
        .bind(node)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM access_groups WHERE id = $1")
        .bind(group)
        .execute(&pool)
        .await
        .unwrap();
}
