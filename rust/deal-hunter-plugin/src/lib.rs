//! Deal Hunter Cindy Plugin - Rust implementation for Cindy plugin system

use deal_hunter_core::{
    AppConfig, BrowserConfig, BrowserManager, BrowserBackend,
    SearchService, StorageManager, VisionFactory,
    models::*, plugin::{CindyPlugin, PluginContext, PluginToolCall, PluginToolResult, cindy_entry},
    error::Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

// Global plugin instance
static mut PLUGIN_INSTANCE: Option<Arc<Mutex<Option<Arc<CindyPlugin>>>>> = None;

/// Initialize the plugin
#[no_mangle]
pub extern "C" fn deal_hunter_plugin_init(context_json: *const u8, context_len: usize) -> i32 {
    let context_slice = unsafe { std::slice::from_raw_parts(context_json, context_len) };
    let context_str = std::str::from_utf8(context_slice).unwrap_or("{}");
    
    let context: PluginContext = match serde_json::from_str(context_str) {
        Ok(ctx) => ctx,
        Err(_) => return -1,
    };

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let result = runtime.block_on(async {
        let plugin = Arc::new(CindyPlugin::new(context).await?);
        let instance = Arc::new(Mutex::new(Some(plugin)));
        unsafe { PLUGIN_INSTANCE = Some(instance); }
        Ok::<_, deal_hunter_core::error::DealHunterError>(())
    });

    match result {
        Ok(_) => 0,
        Err(_) => -1,
    }
}

/// Handle tool call
#[no_mangle]
pub extern "C" fn deal_hunter_plugin_call(tool_json: *const u8, tool_len: usize, result_ptr: *mut *mut u8, result_len: *mut usize) -> i32 {
    let tool_slice = unsafe { std::slice::from_raw_parts(tool_json, tool_len) };
    let tool_str = std::str::from_utf8(tool_slice).unwrap_or("{}");
    
    let call: PluginToolCall = match serde_json::from_str(tool_str) {
        Ok(c) => c,
        Err(_) => return -1,
    };

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let result = runtime.block_on(async {
        unsafe {
            if let Some(instance) = &PLUGIN_INSTANCE {
                let guard = instance.lock().await;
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
            } else {
                PluginToolResult {
                    call_id: call.call_id,
                    ok: false,
                    result: None,
                    error_code: Some("NOT_INITIALIZED".to_string()),
                    message: Some("Plugin instance not found".to_string()),
                    hint: Some("Call initialize first".to_string()),
                }
            }
        }
    });

    let result_json = serde_json::to_vec(&result).unwrap_or_default();
    let len = result_json.len();
    
    unsafe {
        *result_ptr = libc::malloc(len) as *mut u8;
        std::ptr::copy_nonoverlapping(result_json.as_ptr(), *result_ptr, len);
        *result_len = len;
    }
    
    0
}

/// Get tool definitions
#[no_mangle]
pub extern "C" fn deal_hunter_plugin_get_tools(result_ptr: *mut *mut u8, result_len: *mut usize) -> i32 {
    let tools = cindy_entry::get_tool_definitions();
    let result_json = serde_json::to_vec(&tools).unwrap_or_default();
    let len = result_json.len();
    
    unsafe {
        *result_ptr = libc::malloc(len) as *mut u8;
        std::ptr::copy_nonoverlapping(result_json.as_ptr(), *result_ptr, len);
        *result_len = len;
    }
    
    0
}

/// Shutdown the plugin
#[no_mangle]
pub extern "C" fn deal_hunter_plugin_shutdown() -> i32 {
    unsafe {
        PLUGIN_INSTANCE = None;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_context_serialization() {
        let context = PluginContext {
            plugin_id: "deal-hunter".to_string(),
            engine_dir: None,
            python_exe: None,
            config_file: None,
            log_level: "INFO".to_string(),
            search_timeout_minutes: 15,
            settings: Default::default(),
        };
        
        let json = serde_json::to_string(&context).unwrap();
        let parsed: PluginContext = serde_json::from_str(&json).unwrap();
        assert_eq!(context.plugin_id, parsed.plugin_id);
    }
}