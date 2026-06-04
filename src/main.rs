use axum::{
    extract::{Request, State},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
    Form, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use axum_reverse_proxy::ReverseProxy;
use serde::Deserialize;
use sqlx::sqlite::SqlitePool;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    target_url: String,
    session_secret: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "proxyx=info,tower_http=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Database setup
    let db_url = "sqlite:data.sqlite?mode=rwc";
    let db = SqlitePool::connect(db_url).await?;
    
    // Create table if not exists
    sqlx::query("CREATE TABLE IF NOT EXISTS tokens (token TEXT PRIMARY KEY)")
        .execute(&db)
        .await?;

    // Configuration
    let target_url = std::env::var("TARGET_URL").unwrap_or_else(|_| "http://localhost:4096".to_string());
    let session_secret = std::env::var("SESSION_SECRET").unwrap_or_else(|_| "secure-session-secret-key".to_string());
    let listen_port = std::env::var("PORT").unwrap_or_else(|_| "12345".to_string()).parse::<u16>().unwrap_or(12345);

    let state = Arc::new(AppState {
        db: db.clone(),
        target_url: target_url.clone(),
        session_secret,
    });

    // Start CLI management thread
    let db_cli = db.clone();
    tokio::spawn(async move {
        if let Err(e) = run_cli(db_cli).await {
            eprintln!("CLI Error: {}", e);
        }
    });

    // Setup the reverse proxy router
    let proxy_router: Router<Arc<AppState>> = ReverseProxy::new("", &state.target_url).into();

    // Build our application with routes
    let app = Router::new()
        .route("/login", get(login_page).post(login_handler))
        .merge(proxy_router)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    // Run it
    let addr = SocketAddr::from(([0, 0, 0, 0], listen_port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    
    tracing::info!("Proxy server listening on http://{}", addr);
    tracing::info!("Forwarding all authenticated requests to: {}", target_url);
    tracing::info!("Type 'help' in terminal to manage tokens.");
    
    axum::serve(listener, app).await?;
    
    Ok(())
}

async fn run_cli(db: SqlitePool) -> anyhow::Result<()> {
    println!("\n=== Token Management CLI ===");
    println!("Commands: add <token>, list, delete <token>, help, exit");
    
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
                    .execute(&db)
                    .await?;
                println!("Token '{}' added.", token);
            }
            "list" => {
                let rows: Vec<(String,)> = sqlx::query_as("SELECT token FROM tokens")
                    .fetch_all(&db)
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
                    .execute(&db)
                    .await?;
                println!("Token '{}' deleted.", token);
            }
            "help" => {
                println!("Commands:");
                println!("  add <token>    - Add a new access token");
                println!("  list           - List all active tokens");
                println!("  delete <token> - Remove a token");
                println!("  exit           - Close management CLI (server stays running)");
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
