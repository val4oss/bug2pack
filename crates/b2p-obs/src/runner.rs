//! [`OscRunner`]: abstraction over executing `osc api <path>` commands.
//!
//! Restricted to GET operations only: there is no method or body parameter.

use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use b2p_app::AppError;
use tokio::process::Command;
use tokio::sync::Semaphore;

/// Default timeout for executing an `osc api` request (15 seconds).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

/// Default maximum concurrent `osc` subprocess executions.
pub const DEFAULT_CONCURRENCY: usize = 4;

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
    semaphore: Arc<Semaphore>,
}

impl ProcessOscRunner {
    /// Create a new runner with the default 15s timeout and concurrency.
    #[must_use]
    pub fn new() -> Self {
        Self::with_timeout(DEFAULT_TIMEOUT)
    }

    /// Create a runner with a custom timeout.
    #[must_use]
    pub fn with_timeout(timeout: Duration) -> Self {
        Self::with_timeout_and_concurrency(timeout, DEFAULT_CONCURRENCY)
    }

    /// Create a runner with a custom timeout and concurrency limit.
    #[must_use]
    pub fn with_timeout_and_concurrency(
        timeout: Duration,
        concurrency: usize,
    ) -> Self {
        Self {
            timeout,
            semaphore: Arc::new(Semaphore::new(concurrency.max(1))),
        }
    }
}

impl Default for ProcessOscRunner {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse stderr from `osc` into a structured [`AppError`].
pub(crate) fn parse_osc_error(api: &str, path: &str, stderr: &str) -> AppError {
    let trimmed = stderr.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("denied")
    {
        return AppError::Unauthorised(trimmed.to_owned());
    }
    if lower.contains("404") || lower.contains("not found") {
        for line in trimmed.lines() {
            let line_trim = line.trim();
            let line_lower = line_trim.to_ascii_lowercase();
            if line_lower.starts_with("project not found:")
                || line_lower.contains("project not found")
            {
                return AppError::NotFound(line_trim.to_owned());
            }
            if line_lower.starts_with("package not found:")
                || line_lower.contains("package not found")
            {
                return AppError::NotFound(line_trim.to_owned());
            }
        }
        return AppError::NotFound(path.to_owned());
    }
    AppError::Unreachable {
        service: api.to_owned(),
        reason: trimmed.to_owned(),
    }
}

#[async_trait]
impl OscRunner for ProcessOscRunner {
    async fn run(&self, api: &str, path: &str) -> Result<String, AppError> {
        let _permit = self.semaphore.acquire().await.map_err(|_| {
            AppError::Unreachable {
                service: api.to_owned(),
                reason: "runner semaphore closed".to_owned(),
            }
        })?;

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
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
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
            return Err(parse_osc_error(api, path, &stderr));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_missing_package_stderr() {
        let stderr = "Server returned an error: HTTP Error 404: Not Found\n\
                      Package not found: openSUSE:Factory/pkg\n";
        let err = parse_osc_error("https://api.opensuse.org", "/test", stderr);
        assert_eq!(
            err,
            AppError::NotFound(
                "Package not found: openSUSE:Factory/pkg".into()
            )
        );
    }

    #[test]
    fn parses_missing_project_stderr() {
        let stderr = "Server returned an error: HTTP Error 404: Not Found\n\
                      Project not found: openSUSE:Factory\n";
        let err = parse_osc_error("https://api.opensuse.org", "/test", stderr);
        assert_eq!(
            err,
            AppError::NotFound("Project not found: openSUSE:Factory".into())
        );
    }

    #[test]
    fn parses_unauthorised_stderr() {
        let stderr = "HTTP Error 403: Forbidden\nAccess denied\n";
        let err = parse_osc_error("https://api.opensuse.org", "/test", stderr);
        assert_eq!(err, AppError::Unauthorised(stderr.trim().to_owned()));
    }

    #[test]
    fn parses_generic_404_fallback() {
        let stderr = "HTTP Error 404: Not Found\n";
        let err = parse_osc_error("https://api.opensuse.org", "/test", stderr);
        assert_eq!(err, AppError::NotFound("/test".into()));
    }
}
