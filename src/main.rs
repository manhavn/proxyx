use axum::{
    body::Body,
    extract::{Request, State},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
    Form, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use clap::Parser;
use http::StatusCode;
use serde::Deserialize;
use sqlx::sqlite::SqlitePool;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Parser, Debug)]
#[command(
    author, 
    version, 
    about = "ProxyX - A secure Rust reverse proxy with auth", 
    long_about = "EXAMPLES:\n  Run with CLI args:  proxyx -h 0.0.0.0 -p 12345 -db ./data.sqlite --fwt https --fwh google.com --fwp 443\n  Run with ENV vars: ENV_PROXYX_DATA=/path/to/data.sqlite ENV_PROXYX_HOST=localhost ENV_PROXYX_PORT=8000 ENV_FORWARD_PROTO=http proxyx",
    disable_help_flag = true
)]
struct Args {
    /// Host to listen on
    #[arg(short = 'h', long, env = "ENV_PROXYX_HOST", default_value = "0.0.0.0")]
    host: String,

    /// Port to listen on
    #[arg(short = 'p', long, env = "ENV_PROXYX_PORT", default_value_t = 12345)]
    port: u16,

    /// Path to SQLite database file
    #[arg(long = "db", env = "ENV_PROXYX_DATA", default_value = "data.sqlite")]
    db_path: String,

    /// Target URL to forward to (Full URL, overrides individual -fw* flags if set)
    #[arg(short = 't', long, env = "TARGET_URL")]
    target: Option<String>,

    /// Forward target protocol
    #[arg(long = "fwt", env = "ENV_FORWARD_PROTO", default_value = "http")]
    forward_proto: String,

    /// Forward target host
    #[arg(long = "fwh", env = "ENV_FORWARD_HOST", default_value = "localhost")]
    forward_host: String,

    /// Forward target port
    #[arg(long = "fwp", env = "ENV_FORWARD_PORT", default_value_t = 4096)]
    forward_port: u16,

    /// Print help
    #[arg(long, action = clap::ArgAction::Help)]
    help: Option<bool>,
}

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    target_url: Arc<RwLock<String>>,
    session_secret: String,
    client: reqwest::Client,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    // Initialize tracing
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "proxyx=info,tower_http=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Database setup
    let db_url = format!("sqlite:{}?mode=rwc", args.db_path);
    let db = SqlitePool::connect(&db_url).await?;
    
    // Create tables if not exists
    sqlx::query("CREATE TABLE IF NOT EXISTS tokens (token TEXT PRIMARY KEY)")
        .execute(&db)
        .await?;
    
    sqlx::query("CREATE TABLE IF NOT EXISTS config (key TEXT PRIMARY KEY, value TEXT)")
        .execute(&db)
        .await?;

    // Load target_url from DB, or use CLI/Env default
    let saved_target: Option<(String,)> = sqlx::query_as("SELECT value FROM config WHERE key = 'target_url'")
        .fetch_optional(&db)
        .await?;

    let target_url = match saved_target {
        Some(row) => row.0,
        None => {
            let initial_target = match args.target {
                Some(t) => t,
                None => format!("{}://{}:{}", args.forward_proto, args.forward_host, args.forward_port),
            };
            sqlx::query("INSERT INTO config (key, value) VALUES ('target_url', ?)")
                .bind(&initial_target)
                .execute(&db)
                .await?;
            initial_target
        }
    };

    // Configuration
    let session_secret = std::env::var("SESSION_SECRET").unwrap_or_else(|_| "secure-session-secret-key".to_string());

    let state = Arc::new(AppState {
        db: db.clone(),
        target_url: Arc::new(RwLock::new(target_url)),
        session_secret,
        client: reqwest::Client::new(),
    });

    // Start CLI management thread
    let state_cli = state.clone();
    tokio::spawn(async move {
        if let Err(e) = run_cli(state_cli).await {
            eprintln!("CLI Error: {}", e);
        }
    });

    // Build our application with routes
    let app = Router::new()
        .route("/login", get(login_page).post(login_handler))
        .fallback(proxy_handler)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    // Run it
    let addr_str = format!("{}:{}", args.host, args.port);
    let addr: SocketAddr = addr_str.parse().expect("Invalid host or port");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    
    tracing::info!("ProxyX server listening on http://{}", addr);
    tracing::info!("Type 'help' in terminal to manage tokens and configuration.");
    
    axum::serve(listener, app).await?;
    
    Ok(())
}

async fn run_cli(state: Arc<AppState>) -> anyhow::Result<()> {
    println!("\n=== ProxyX Management CLI ===");
    println!("Commands: add <token>, list, delete <token>, set-forward <url>, get-forward, help, exit");
    
    loop {
        print!("> ");
        io::stdout().flush()?;
        
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let parts: Vec<&str> = input.trim().split_whitespace().collect();
        
        if parts.is_empty() { continue; }
        
        match parts[0] {
            "add" => {
                if parts.len() < 2 { println!("Usage: add <token>"); continue; }
                let token = parts[1];
                sqlx::query("INSERT OR IGNORE INTO tokens (token) VALUES (?)")
                    .bind(token)
                    .execute(&state.db)
                    .await?;
                println!("Token '{}' added.", token);
            }
            "list" => {
                let rows: Vec<(String,)> = sqlx::query_as("SELECT token FROM tokens")
                    .fetch_all(&state.db)
                    .await?;
                println!("Active Tokens:");
                for row in rows {
                    println!(" - {}", row.0);
                }
            }
            "delete" => {
                if parts.len() < 2 { println!("Usage: delete <token>"); continue; }
                let token = parts[1];
                sqlx::query("DELETE FROM tokens WHERE token = ?")
                    .bind(token)
                    .execute(&state.db)
                    .await?;
                println!("Token '{}' deleted.", token);
            }
            "set-forward" => {
                if parts.len() < 2 { println!("Usage: set-forward <url>"); continue; }
                let url = parts[1];
                sqlx::query("UPDATE config SET value = ? WHERE key = 'target_url'")
                    .bind(url)
                    .execute(&state.db)
                    .await?;
                let mut target = state.target_url.write().await;
                *target = url.to_string();
                println!("Forward target updated to: {}", url);
            }
            "get-forward" => {
                let target = state.target_url.read().await;
                println!("Current forward target: {}", *target);
            }
            "help" => {
                println!("Commands:");
                println!("  add <token>         - Add a new access token");
                println!("  list                - List all active tokens");
                println!("  delete <token>      - Remove a token");
                println!("  set-forward <url>   - Change the target forward URL");
                println!("  get-forward         - View the current forward URL");
                println!("  exit                - Close management CLI");
            }
            "exit" => break,
            _ => println!("Unknown command. Type 'help' for usage."),
        }
    }
    Ok(())
}

async fn login_page() -> Html<&'static str> {
    Html(r#"
        <!DOCTYPE html>
        <html>
        <head>
            <title>Login - ProxyX</title>
            <style>
                body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; display: flex; justify-content: center; align-items: center; height: 100vh; background-color: #f0f2f5; margin: 0; }
                .login-container { background: white; padding: 2.5rem; border-radius: 12px; box-shadow: 0 8px 24px rgba(0,0,0,0.1); width: 100%; max-width: 350px; }
                h1 { font-size: 1.5rem; margin-bottom: 1.5rem; color: #1c1e21; text-align: center; }
                input { width: 100%; padding: 0.75rem; margin-bottom: 1.25rem; border: 1px solid #ddd; border-radius: 6px; box-sizing: border-box; font-size: 1rem; }
                input:focus { outline: none; border-color: #007bff; box-shadow: 0 0 0 2px rgba(0,123,255,0.25); }
                button { width: 100%; padding: 0.75rem; background-color: #007bff; color: white; border: none; border-radius: 6px; cursor: pointer; font-size: 1rem; font-weight: 600; transition: background-color 0.2s; }
                button:hover { background-color: #0056b3; }
            </style>
        </head>
        <body>
            <div class="login-container">
                <h1>Enter Proxy Token</h1>
                <form method="post" action="/login">
                    <input type="password" name="token" placeholder="Enter access token" required autofocus>
                    <button type="submit">Unlock Proxy</button>
                </form>
            </div>
        </body>
        </html>
    "#)
}

#[derive(Deserialize)]
struct LoginData {
    token: String,
}

async fn login_handler(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    Form(data): Form<LoginData>,
) -> (CookieJar, impl IntoResponse) {
    let result = sqlx::query("SELECT 1 FROM tokens WHERE token = ?")
        .bind(&data.token)
        .fetch_optional(&state.db)
        .await;

    match result {
        Ok(Some(_)) => {
            let mut cookie = Cookie::new("session_token", state.session_secret.clone());
            cookie.set_path("/");
            cookie.set_http_only(true);
            let jar = jar.add(cookie);
            tracing::info!("Successful login with token");
            (jar, Redirect::to("/").into_response())
        }
        _ => {
            tracing::warn!("Invalid token attempt");
            (jar, Redirect::to("/login?error=1").into_response())
        }
    }
}

async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if path == "/login" {
        return next.run(req).await;
    }
    let is_authenticated = jar
        .get("session_token")
        .map(|cookie| cookie.value() == state.session_secret)
        .unwrap_or(false);
    if is_authenticated {
        next.run(req).await
    } else {
        tracing::debug!("Unauthorized access attempt to {}, redirecting to /login", path);
        Redirect::to("/login").into_response()
    }
}

async fn proxy_handler(
    State(state): State<Arc<AppState>>,
    req: Request,
) -> Response {
    let target_base_url = state.target_url.read().await.clone();
    let method = req.method().clone();
    let path_query = req.uri().path_and_query().map(|v| v.as_str()).unwrap_or("");
    let url = format!("{}{}", target_base_url.trim_end_matches('/'), path_query);
    let mut client_req = state.client.request(method, &url);
    for (name, value) in req.headers().iter() {
        if name != http::header::HOST {
            client_req = client_req.header(name, value);
        }
    }
    let body_bytes = match axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024).await {
        Ok(bytes) => bytes,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("Failed to read request body: {}", e)).into_response(),
    };
    client_req = client_req.body(body_bytes);
    match client_req.send().await {
        Ok(res) => {
            let status = res.status();
            let mut response_builder = Response::builder().status(status);
            if let Some(headers) = response_builder.headers_mut() {
                for (name, value) in res.headers().iter() {
                    headers.insert(name, value.clone());
                }
            }
            let body = Body::from_stream(res.bytes_stream());
            response_builder.body(body).unwrap_or_else(|e| {
                (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to build response: {}", e)).into_response()
            })
        }
        Err(e) => {
            tracing::error!("Proxy error: {}", e);
            (StatusCode::BAD_GATEWAY, format!("Proxy error: {}", e)).into_response()
        }
    }
}
