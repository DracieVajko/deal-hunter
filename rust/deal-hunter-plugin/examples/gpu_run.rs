//! Drive the plugin's exported C ABI directly: init -> get_tools -> deals_search (GPU) -> free -> shutdown.

fn take_buffer(ptr: *mut u8, len: usize) -> Vec<u8> {
    unsafe {
        let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
        deal_hunter_plugin::deal_hunter_plugin_free(ptr, len);
        bytes
    }
}

fn main() {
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
    println!("get_tools rc = {} -> {} tools: {}", rc, names.len(), names.join(", "));

    let call = serde_json::json!({
        "call_id": "demo-gpu-1",
        "tool": "deals_search",
        "args": {
            "prompt": "rtx 3060",
            "category": "electronics",
            "max_price": 300,
            "min_vram_gb": 8,
            "max_tdp_watts": 250,
            "min_tdp_watts": 0,
            "require_video_output": false,
            "sites": ["bazos"]
        }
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
