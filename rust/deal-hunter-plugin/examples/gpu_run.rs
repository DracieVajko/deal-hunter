//! Drive the plugin's exported C ABI directly with a single prompt:
//! init -> get_tools -> deals_search (AI configures everything) -> free -> shutdown.
//!
//! Usage: cargo run --release -p deal-hunter-plugin --example gpu_run -- "RTX 3060 12GB under 250 EUR"

fn take_buffer(ptr: *mut u8, len: usize) -> Vec<u8> {
    unsafe {
        let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
        deal_hunter_plugin::deal_hunter_plugin_free(ptr, len);
        bytes
    }
}

fn main() {
    let prompt = std::env::args().nth(1).unwrap_or_else(|| "RTX 3060 12GB under 250 EUR".to_string());

    let context = serde_json::json!({
        "plugin_id": "deal-hunter",
        "engine_dir": null,
        "python_exe": null,
        "config_file": null,
        "log_level": "warn",
        "search_timeout_minutes": 10,
        "settings": {}
    })
    .to_string();

    let rc = unsafe { deal_hunter_plugin::deal_hunter_plugin_init(context.as_ptr(), context.len()) };
    println!("init rc = {}", rc);
    if rc != 0 {
        std::process::exit(1);
    }

    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut len = 0usize;
    let rc = unsafe { deal_hunter_plugin::deal_hunter_plugin_get_tools(&mut ptr, &mut len) };
    let tools: serde_json::Value = serde_json::from_slice(&take_buffer(ptr, len)).unwrap();
    let names: Vec<&str> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    println!("get_tools rc = {} -> {} tools", rc, names.len());

    // Only the prompt: the plugin derives category, condition, price, specs, sites and query.
    let call = serde_json::json!({
        "call_id": "demo-gpu-1",
        "tool": "deals_search",
        "args": { "prompt": prompt }
    })
    .to_string();

    let mut ptr2: *mut u8 = std::ptr::null_mut();
    let mut len2 = 0usize;
    let rc = unsafe {
        deal_hunter_plugin::deal_hunter_plugin_call(call.as_ptr(), call.len(), &mut ptr2, &mut len2)
    };
    let result: serde_json::Value = serde_json::from_slice(&take_buffer(ptr2, len2)).unwrap();
    println!("deals_search rc = {}", rc);
    println!("{}", serde_json::to_string_pretty(&result).unwrap());

    unsafe { deal_hunter_plugin::deal_hunter_plugin_shutdown() };
}
