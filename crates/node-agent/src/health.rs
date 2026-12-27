use std::sync::Mutex;

/// Last unrecovered error, reported in heartbeats; empty means healthy.
#[derive(Default)]
pub struct Health {
    last_error: Mutex<String>,
}

impl Health {
    pub fn set_error(&self, msg: impl Into<String>) {
        if let Ok(mut g) = self.last_error.lock() {
            *g = msg.into();
        }
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.last_error.lock() {
            g.clear();
        }
    }

    pub fn last_error(&self) -> String {
        self.last_error
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}
