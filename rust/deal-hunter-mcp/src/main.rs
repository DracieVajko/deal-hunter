//! Deal Hunter MCP Server - Model Context Protocol server for deal searching

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use deal_hunter_core::{
    AppConfig, BrowserConfig, BrowserManager, BrowserBackend,
    SearchService, StorageManager, VisionFactory,
    McpServer, mcp::stdio,
    models::*, error::Result,
};
use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, Level};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "deal-hunter-mcp")]
#[command(about = "Deal Hunter MCP Server")]
struct Args {
    /// Config file path
    #[arg(short, long)]
    config: Option<PathBuf>,

    /// Log level
    #[arg(short, long, default_value = "info")]
    log_level: String,

    /// Transport type (stdio, sse, http)
    #[arg(long, default_value = "stdio")]
    transport: String,

    /// Interface to bind HTTP/SSE transport to (loopback by default)
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Port for HTTP/SSE transport
    #[arg(long, default_value = "3000")]
    port: u16,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Initialize logging
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(&args.log_level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    // Load config
    let config = if let Some(config_path) = args.config {
        AppConfig::load_from_file(&config_path)?
    } else {
        AppConfig::default()
    };

    // Initialize storage
    let db_path = PathBuf::from(&config.storage.db_path);
    let storage = Arc::new(StorageManager::new(&db_path).await?);

    // Initialize browser manager
    let mut browser_manager = BrowserManager::new(BrowserConfig {
        backend: BrowserBackend::Playwright,
        headless: config.browser.headless,
        slow_mo: config.browser.slow_mo,
        user_data_dir: Some(config.browser.user_data_dir.to_string_lossy().to_string()),
        cdp_endpoint: config.browser.cdp_endpoint.clone(),
        ..Default::default()
    });
    browser_manager.initialize().await?;
    let browser_manager = Arc::new(browser_manager);

    // Initialize vision analyzer
    let vision_analyzer = VisionFactory::create(&config.vision);

    // Create search service
    let search_service = Arc::new(SearchService::new(
        config.clone(),
        storage.clone(),
        browser_manager,
        vision_analyzer,
    ));

    // Create MCP server
    let mcp_server = Arc::new(McpServer::new(config, storage, search_service));
    mcp_server.initialize().await?;

    info!("Deal Hunter MCP Server starting on {} transport", args.transport);

    match args.transport.as_str() {
        "stdio" => {
            stdio::run_server(mcp_server).await?;
        }
        "sse" => {
            run_sse_server(mcp_server, &args.host, args.port).await?;
        }
        "http" => {
            run_http_server(mcp_server, &args.host, args.port).await?;
        }
        _ => {
            return Err(deal_hunter_core::error::DealHunterError::Mcp(
                format!("Unknown transport: {}", args.transport)
            ));
        }
    }

    Ok(())
}

async fn run_sse_server(server: Arc<McpServer>, host: &str, port: u16) -> Result<()> {
    use axum::{
        extract::{State, WebSocketUpgrade},
        response::Response,
        routing::{get, post},
        Json, Router,
    };
    use serde_json::Value;
    use tokio::net::TcpListener;

    #[derive(Clone)]
    struct ServerState {
        server: Arc<McpServer>,
    }

    async fn sse_handler(
        ws: WebSocketUpgrade,
        State(state): State<ServerState>,
    ) -> Response {
        ws.on_upgrade(move |socket| handle_ws(socket, state.server))
    }

    async fn handle_ws(mut socket: axum::extract::ws::WebSocket, server: Arc<McpServer>) {
        use axum::extract::ws::Message;
        use futures_util::{SinkExt, StreamExt};
        
        while let Some(msg) = socket.next().await {
            if let Ok(Message::Text(text)) = msg {
                if let Ok(request) = serde_json::from_str::<Value>(&text) {
                    let response = handle_mcp_request(server.clone(), request).await;
                    if let Ok(json) = serde_json::to_string(&response) {
                        let _ = socket.send(Message::Text(json)).await;
                    }
                }
            }
        }
    }

    async fn http_handler(
        State(state): State<ServerState>,
        Json(request): Json<Value>,
    ) -> Json<Value> {
        Json(handle_mcp_request(state.server, request).await)
    }

    async fn handle_mcp_request(server: Arc<McpServer>, request: Value) -> Value {
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "deal-hunter", "version": "0.1.0"}
                    }
                })
            }
            "tools/list" => {
                let tools = server.list_tools().await.unwrap_or_default();
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {"tools": tools}
                })
            }
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
                
                let call = deal_hunter_core::mcp::McpToolCall { name: name.to_string(), arguments };
                let result = server.call_tool(call).await.unwrap_or_else(|e| deal_hunter_core::mcp::McpToolResult {
                    content: vec![deal_hunter_core::mcp::McpContent::Text { text: format!("Error: {}", e) }],
                    is_error: true,
                });

                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": result.content,
                        "isError": result.is_error
                    }
                })
            }
            _ => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32601, "message": "Method not found"}
                })
            }
        }
    }

    let app = Router::new()
        .route("/sse", get(sse_handler))
        .route("/mcp", post(http_handler))
        .with_state(ServerState { server });

    // Loopback by default: the HTTP/SSE transports have no authentication.
    // Cross-origin browser access is not enabled; use stdio or an explicit
    // localhost client instead of exposing the tool surface to the network.
    let listener = TcpListener::bind(format!("{}:{}", host, port)).await?;
    info!("SSE server listening on {}:{}", host, port);
    axum::serve(listener, app).await?;

    Ok(())
}

async fn run_http_server(server: Arc<McpServer>, host: &str, port: u16) -> Result<()> {
    // HTTP transport is similar to SSE but without WebSocket upgrade
    run_sse_server(server, host, port).await
}