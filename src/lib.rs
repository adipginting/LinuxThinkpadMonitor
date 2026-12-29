//! Linux services shared by the GPUI application, hardware tests and packagers.
//! None of these modules requires a window or a running display server.

pub mod battery;
pub mod environment;
pub mod fan_control;
pub mod fan_curve;
pub mod hardware_root;
pub mod mcp;
pub mod monitor;
pub mod performance;
pub mod permissions;
mod privileged;
pub mod security;
pub mod settings;
pub mod sync;
pub mod system_info;

static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();

/// Service tasks and the GPUI event loop are separate. Calls from the UI are
/// dispatched on this runtime; none of them requires a webview/IPC bridge.
pub fn service() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("thinkutils-service")
            .enable_all()
            .build()
            .expect("service runtime")
    })
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> ApiResponse<T> {
    pub fn into_result(self) -> Result<T, String> {
        self.data
            .filter(|_| self.success)
            .ok_or_else(|| self.error.unwrap_or_else(|| "No data returned".into()))
    }
}
