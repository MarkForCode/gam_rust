use axum::{
    routing::{get, post, put, patch, delete},
    Router,
};
use std::net::SocketAddr;
use std::sync::Arc;
use gam_shared::db::DbPoolRef;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod handlers;
mod services;
mod middleware;

#[derive(Clone)]
struct AppState {
    db: DbPoolRef,
}

#[tokio::main]
async fn main() {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "gam_guild=debug,tower=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Database
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgresql://postgres:postgres@localhost:5432/gam_db".to_string());
    
    let pool = gam_shared::db::create_pool(&database_url)
        .await
        .expect("Failed to create database pool");
    let db = Arc::new(pool);
    
    tracing::info!("Connected to database");

    tracing::info!("Starting GAM Guild API on http://0.0.0.0:8834");

    // CORS
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    // State
    let state = AppState { db: db.clone() };

    // Routes - create Router with state type, then provide state
    // Public routes (no auth required)
    let public_routes = Router::<AppState>::new()
        .route("/api/v1/guild/login", get(handlers::login::get_captcha))
        .route("/api/v1/guild/login", post(handlers::login::login));

    // Protected routes (auth required) - all handlers require Extension<Claims>
    let protected_routes = Router::<AppState>::new()
        // Commodity
        .route("/api/v1/guild/commodity", get(handlers::commodity::list))
        .route("/api/v1/guild/commodity", post(handlers::commodity::create))
        .route("/api/v1/guild/commodity/:id", get(handlers::commodity::get))
        .route("/api/v1/guild/commodity/:id", patch(handlers::commodity::update))
        .route("/api/v1/guild/commodity/:id", delete(handlers::commodity::delete))
        .route("/api/v1/guild/commodity/manage", get(handlers::commodity::manage_list))
        
        // Deal
        .route("/api/v1/guild/deal", get(handlers::deal::list))
        .route("/api/v1/guild/deal/apply", post(handlers::deal::apply))
        .route("/api/v1/guild/deal/approve", post(handlers::deal::approve))
        .route("/api/v1/guild/deal/buyer-confirm", post(handlers::deal::buyer_confirm))
        .route("/api/v1/guild/deal/seller-confirm", post(handlers::deal::seller_confirm))
        
        // Account
        .route("/api/v1/guild/account", get(handlers::account::list))
        .route("/api/v1/guild/account/:id/role", patch(handlers::account::set_role))
        
        // Guild Role
        .route("/api/v1/guild/role", get(handlers::guild_role::list))
        .route("/api/v1/guild/role", post(handlers::guild_role::create))
        .route("/api/v1/guild/role/:id", put(handlers::guild_role::update))
        .route("/api/v1/guild/role/:id", delete(handlers::guild_role::delete))
        
        // Invite
        .route("/api/v1/guild/invite", get(handlers::invite::list))
        .route("/api/v1/guild/invite", post(handlers::invite::create))
        .route("/api/v1/guild/invite/accept", post(handlers::invite::accept))
        .route("/api/v1/guild/invite/:code", get(handlers::invite::get_by_code));

    // Merge routes
    let app = public_routes
        .merge(protected_routes)
        .layer(cors)
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 9000));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    
    axum::serve(listener, app).await.unwrap();
}