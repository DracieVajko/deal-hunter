//! Deal Hunter Cindy Plugin - Rust implementation for Cindy plugin system

use deal_hunter_core::{
    plugin::{CindyPlugin, PluginContext, PluginToolCall, PluginToolResult, cindy_entry},
    error::Result,
};
use serde_json::Value;
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

/// Global plugin instance. `OnceLock` + `Mutex` keeps access sound under concurrent FFI calls.
fn plugin_slot() -> &'static Mutex<Option<Arc<CindyPlugin>>> {
    static PLUGIN: OnceLock<Mutex<Option<Arc<CindyPlugin>>>> = OnceLock::new();
    PLUGIN.get_or_init(|| Mutex::new(None))
}

/// One shared runtime for the lifetime of the library (a runtime per call was wasteful).
fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to build tokio runtime")
    })
}

/// Copy `bytes` into a malloc'd buffer handed to the host.
fn write_buffer(result_ptr: *mut *mut u8, result_len: *mut usize, bytes: &[u8]) -> i32 {
    if result_ptr.is_null() || result_len.is_null() {
        return -1;
    }
    unsafe {
        let buf = libc::malloc(bytes.len().max(1)) as *mut u8;
        if buf.is_null() {
            return -1;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        *result_ptr = buf;
        *result_len = bytes.len();
    }
    0
}

/// Initialize the plugin from a JSON context.
///
/// # Safety
/// `context_json` must point to `context_len` readable bytes owned by the caller.
#[no_mangle]
pub unsafe extern "C" fn deal_hunter_plugin_init(context_json: *const u8, context_len: usize) -> i32 {
    if context_json.is_null() {
        return -1;
    }
    let context_slice = std::slice::from_raw_parts(context_json, context_len);
    let context: PluginContext = match serde_json::from_slice(context_slice) {
        Ok(ctx) => ctx,
        Err(e) => {
            eprintln!("deal_hunter_plugin_init: invalid context JSON: {}", e);
            return -1;
        }
    };

    runtime().block_on(async {
        match CindyPlugin::new(context).await {
            Ok(plugin) => {
                *plugin_slot().lock().await = Some(Arc::new(plugin));
                0
            }
            Err(e) => {
                eprintln!("deal_hunter_plugin_init: {}", e);
                -1
            }
        }
    })
}

/// Handle one tool call.
///
/// # Safety
/// `tool_json` must point to `tool_len` readable bytes; `result_ptr`/`result_len`
/// must be writable. Release the returned buffer with `deal_hunter_plugin_free`.
#[no_mangle]
pub unsafe extern "C" fn deal_hunter_plugin_call(
    tool_json: *const u8,
    tool_len: usize,
    result_ptr: *mut *mut u8,
    result_len: *mut usize,
) -> i32 {
    if tool_json.is_null() {
        return -1;
    }
    let tool_slice = std::slice::from_raw_parts(tool_json, tool_len);
    let call: PluginToolCall = match serde_json::from_slice(tool_slice) {
        Ok(c) => c,
        Err(_) => return -1,
    };

    let result = runtime().block_on(async {
        let guard = plugin_slot().lock().await;
        if let Some(plugin) = guard.as_ref() {
            plugin.handle_tool_call(call).await
        } else {
            PluginToolResult {
                call_id: call.call_id,
                ok: false,
                result: None,
                error_code: Some("NOT_INITIALIZED".to_string()),
                message: Some("Plugin not initialized".to_string()),
                hint: Some("Call initialize first".to_string()),
            }
        }
    });

    let bytes = serde_json::to_vec(&result).unwrap_or_default();
    write_buffer(result_ptr, result_len, &bytes)
}

/// Get tool definitions as JSON.
///
/// # Safety
/// `result_ptr`/`result_len` must be writable; release the buffer with `deal_hunter_plugin_free`.
#[no_mangle]
pub unsafe extern "C" fn deal_hunter_plugin_get_tools(result_ptr: *mut *mut u8, result_len: *mut usize) -> i32 {
    let tools = cindy_entry::get_tool_definitions();
    let bytes = serde_json::to_vec(&tools).unwrap_or_default();
    write_buffer(result_ptr, result_len, &bytes)
}

/// Free a buffer previously returned by this library.
///
/// # Safety
/// `ptr` must come from one of the functions above and be freed only once.
#[no_mangle]
pub unsafe extern "C" fn deal_hunter_plugin_free(ptr: *mut u8, _len: usize) {
    if !ptr.is_null() {
        libc::free(ptr as *mut libc::c_void);
    }
}

/// Shut the plugin down and drop its state.
#[no_mangle]
pub extern "C" fn deal_hunter_plugin_shutdown() -> i32 {
    runtime().block_on(async {
        *plugin_slot().lock().await = None;
    });
    0
}

// For Cindy's JavaScript plugin interface, also provide async functions
pub mod cindy_js {
    use super::*;
    use deal_hunter_core::plugin::cindy_entry;

    /// Initialize plugin for Cindy JS interface
    pub async fn initialize(context: PluginContext) -> Result<()> {
        cindy_entry::initialize(context).await
    }

    /// Handle tool call for Cindy JS interface
    pub async fn handle_call(tool: String, args: Value, call_id: String) -> PluginToolResult {
        cindy_entry::handle_call(tool, args, call_id).await
    }

    /// Get tool definitions for Cindy JS interface
    pub fn get_tools() -> Vec<Value> {
        cindy_entry::get_tool_definitions()
    }
}
