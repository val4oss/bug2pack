use std::sync::{Arc, Mutex};
use std::time::Duration;

use b2p_app::AppError;

#[derive(Debug, Default)]
struct State {
    latency: Duration,
    failure: Option<AppError>,
}

/// Artificial latency and failures for a fake service.
///
/// A `Faults` is a handle: clones share the same settings, so a test can keep
/// one while the service is moved into the application, and change the
/// behaviour while it runs.
#[derive(Debug, Clone, Default)]
pub struct Faults {
    state: Arc<Mutex<State>>,
}

impl Faults {
    /// Make every call wait `latency` before answering.
    pub fn set_latency(&self, latency: Duration) {
        crate::lock(&self.state).latency = latency;
    }

    /// Make every call fail with `error` until [`Faults::recover`].
    pub fn fail_with(&self, error: AppError) {
        crate::lock(&self.state).failure = Some(error);
    }

    /// Stop failing; latency is left unchanged.
    pub fn recover(&self) {
        crate::lock(&self.state).failure = None;
    }

    /// Called at the start of every port call: wait, then fail if asked.
    pub(crate) async fn gate(&self) -> Result<(), AppError> {
        // Copy the settings out so the lock is not held across the await.
        let (latency, failure) = {
            let state = crate::lock(&self.state);
            (state.latency, state.failure.clone())
        };
        if !latency.is_zero() {
            tokio::time::sleep(latency).await;
        }
        failure.map_or(Ok(()), Err)
    }
}
