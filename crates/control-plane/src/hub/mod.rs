//! Registry of connected agents (outbound-only streams) and per-node ordering locks.

mod runtime;

pub use runtime::NodeRuntime;

use dashmap::DashMap;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, RwLock,
};
use tokio::sync::{mpsc, Mutex};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use xray_common::proto::xrayctl::v1::ControlMessage;

pub struct NodeConn {
    pub conn_id: u64,
    tx: mpsc::Sender<ControlMessage>,
    cancel: CancellationToken,
    pub runtime: RwLock<NodeRuntime>,
}

impl NodeConn {
    /// Resolves when the hub asks this connection to close (replaced, revoked, shutdown).
    pub async fn cancelled(&self) {
        self.cancel.cancelled().await;
    }

    pub async fn send(&self, msg: ControlMessage) -> bool {
        self.tx.send(msg).await.is_ok()
    }

    pub fn runtime_snapshot(&self) -> NodeRuntime {
        self.runtime.read().map(|r| r.clone()).unwrap_or_default()
    }

    pub fn update_runtime(&self, f: impl FnOnce(&mut NodeRuntime)) {
        if let Ok(mut r) = self.runtime.write() {
            f(&mut r);
        }
    }
}

#[derive(Default)]
pub struct NodeHub {
    conns: DashMap<Uuid, Arc<NodeConn>>,
    locks: DashMap<Uuid, Arc<Mutex<()>>>,
    next_conn_id: AtomicU64,
}

impl NodeHub {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new connection; a previous connection of the same node is told to close.
    pub fn register(&self, node_id: Uuid) -> (Arc<NodeConn>, mpsc::Receiver<ControlMessage>) {
        let (tx, rx) = mpsc::channel(256);
        let conn = Arc::new(NodeConn {
            conn_id: self.next_conn_id.fetch_add(1, Ordering::Relaxed) + 1,
            tx,
            cancel: CancellationToken::new(),
            runtime: RwLock::new(NodeRuntime::default()),
        });
        if let Some(old) = self.conns.insert(node_id, conn.clone()) {
            old.cancel.cancel();
        }
        (conn, rx)
    }

    /// Removes the connection if it is still the registered one. Returns whether the node is
    /// still connected through a newer connection.
    pub fn unregister(&self, node_id: Uuid, conn_id: u64) -> bool {
        self.conns.remove_if(&node_id, |_, c| c.conn_id == conn_id);
        self.conns.contains_key(&node_id)
    }

    /// Sends to the node if connected; `false` if offline or the stream is closing.
    pub async fn send(&self, node_id: Uuid, msg: ControlMessage) -> bool {
        let conn = self.conns.get(&node_id).map(|e| e.value().clone());
        match conn {
            Some(c) => c.send(msg).await,
            None => false,
        }
    }

    pub fn is_online(&self, node_id: Uuid) -> bool {
        self.conns.contains_key(&node_id)
    }

    pub fn online_ids(&self) -> Vec<Uuid> {
        self.conns.iter().map(|e| *e.key()).collect()
    }

    pub fn runtime(&self, node_id: Uuid) -> Option<NodeRuntime> {
        self.conns
            .get(&node_id)
            .map(|e| e.value().runtime_snapshot())
    }

    /// Closes the node's stream (certificate revoked, node deleted).
    pub fn disconnect(&self, node_id: Uuid) {
        if let Some(c) = self.conns.get(&node_id) {
            c.cancel.cancel();
        }
    }

    pub fn disconnect_all(&self) {
        for entry in self.conns.iter() {
            entry.value().cancel.cancel();
        }
    }

    /// Serialises "allocate sequence id + send" per node so deltas reach the agent in order.
    pub fn node_lock(&self, node_id: Uuid) -> Arc<Mutex<()>> {
        self.locks.entry(node_id).or_default().value().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn register_replace_unregister() {
        let hub = NodeHub::new();
        let id = Uuid::new_v4();
        let (first, mut rx1) = hub.register(id);
        assert!(hub.is_online(id));

        let msg = ControlMessage { payload: None };
        assert!(hub.send(id, msg.clone()).await);
        assert!(rx1.recv().await.is_some());

        let (second, _rx2) = hub.register(id);
        assert!(first.cancel.is_cancelled(), "old connection must be closed");
        assert!(!second.cancel.is_cancelled());

        // The stale connection must not remove the new one.
        assert!(hub.unregister(id, first.conn_id));
        assert!(hub.is_online(id));
        assert!(!hub.unregister(id, second.conn_id));
        assert!(!hub.is_online(id));
        assert!(!hub.send(id, msg).await);
    }

    #[test]
    fn locks_are_per_node_and_shared() {
        let hub = NodeHub::new();
        let a = Uuid::new_v4();
        assert!(Arc::ptr_eq(&hub.node_lock(a), &hub.node_lock(a)));
        assert!(!Arc::ptr_eq(
            &hub.node_lock(a),
            &hub.node_lock(Uuid::new_v4())
        ));
    }
}
