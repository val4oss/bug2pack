//! [`OscRunner`]: abstraction over executing `osc api <path>` commands.
//!
//! Restricted to GET operations only: there is no method or body parameter.

use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use b2p_app::AppError;
use tokio::process::Command;

/// Default timeout for executing an `osc api` request (15 seconds).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

/// Abstraction over executing `osc -A <api> api <path>`.
///
/// Restricted to GET only: no method parameter, no body parameter.
#[async_trait]
pub trait OscRunner: Send + Sync {
    /// Execute `osc -A <api> api <path>` and return stdout, or an [`AppError`].
    async fn run(&self, api: &str, path: &str) -> Result<String, AppError>;
}

/// Real [`OscRunner`] executing the `osc` CLI binary using [`tokio::process`].
#[derive(Debug, Clone)]
pub struct ProcessOscRunner {
    timeout: Duration,
}

impl ProcessOscRunner {
    /// Create a new runner with the default 15s timeout.
    #[must_use]
    pub const fn new() -> Self {
        Self::with_timeout(DEFAULT_TIMEOUT)
    }

    /// Create a runner with a custom timeout.
    #[must_use]
    pub const fn with_timeout(timeout: Duration) -> Self {
        Self { timeout }
    }
}

impl Default for ProcessOscRunner {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl OscRunner for ProcessOscRunner {
    async fn run(&self, api: &str, path: &str) -> Result<String, AppError> {
        tracing::debug!(
            api = api,
            path = path,
            "ProcessOscRunner: running osc api"
        );
        let child = Command::new("osc")
            .arg("-A")
            .arg(api)
            .arg("api")
            .arg(path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    AppError::Unreachable {
                        service: api.to_owned(),
                        reason: "osc is not installed".to_owned(),
                    }
                } else {
                    AppError::Unreachable {
                        service: api.to_owned(),
                        reason: e.to_string(),
                    }
                }
            })?;

        let output =
            match tokio::time::timeout(self.timeout, child.wait_with_output())
                .await
            {
                Ok(Ok(out)) => out,
                Ok(Err(e)) => {
                    return Err(AppError::Unreachable {
                        service: api.to_owned(),
                        reason: e.to_string(),
                    });
                }
                Err(_) => {
                    return Err(AppError::Unreachable {
                        service: api.to_owned(),
                        reason: format!(
                            "osc api request timed out after {:?}",
                            self.timeout
                        ),
                    });
                }
            };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            tracing::debug!(
                api = api,
                path = path,
                code = ?output.status.code(),
                stderr = %stderr,
                "ProcessOscRunner: osc api failed"
            );
            let lower = stderr.to_ascii_lowercase();
            if lower.contains("404") || lower.contains("not found") {
                return Err(AppError::NotFound(path.to_owned()));
            }
            if lower.contains("401")
                || lower.contains("403")
                || lower.contains("denied")
            {
                return Err(AppError::Unauthorised(stderr));
            }
            return Err(AppError::Unreachable {
                service: api.to_owned(),
                reason: stderr,
            });
        }

        let stdout = String::from_utf8(output.stdout).map_err(|e| {
            AppError::Unreachable {
                service: api.to_owned(),
                reason: format!("invalid UTF-8 from osc: {e}"),
            }
        })?;
        Ok(stdout)
    }
}
