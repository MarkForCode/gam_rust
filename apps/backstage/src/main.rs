use axum::{
    routing::{get, post, put, patch, delete},
    Router, extract::State, extract::Extension,
};
use std::net::SocketAddr;
use std::sync::Arc;
use gam_shared::db::DbPoolRef;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use gam_shared::error::AppError;
use gam_shared::jwt::Claims;
use serde::{Deserialize, Serialize};

mod handlers;

use handlers::login::CaptchaStore;

#[derive(Clone)]
struct AppState {
    db: DbPoolRef,
    captcha_store: Arc<CaptchaStore>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "gam_backstage=debug,tower=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgresql://postgres:postgres@localhost:5432/gam_db".to_string());
    
    let pool = gam_shared::db::create_pool(&database_url)
        .await
        .expect("Failed to create database pool");
    let db = Arc::new(pool);
    
    tracing::info!("Connected to database");
    tracing::info!("Starting GAM Backstage API on http://0.0.0.0:8833");

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let captcha_store = Arc::new(CaptchaStore::new());
    let state = AppState { 
        db: db.clone(),
        captcha_store: captcha_store.clone(),
    };

    let app = Router::<AppState>::new()
        // Login
        .route("/api/v1/backstage/login/captcha", get(handlers::login::get_captcha_with_id))
        .route("/api/v1/backstage/login/captcha/code", get(handlers::login::get_captcha_code))
        .route("/api/v1/backstage/login", post(handlers::login::login))
        
        // Manager
        .route("/api/v1/backstage/manager", get(handlers::manager::list))
        .route("/api/v1/backstage/manager", post(handlers::manager::create))
        .route("/api/v1/backstage/manager/:id", patch(handlers::manager::update))
        .route("/api/v1/backstage/manager/:id", delete(handlers::manager::delete))
        
        // Trial
        .route("/api/v1/backstage/trial", get(handlers::trial::list))
        .route("/api/v1/backstage/trial/:id/confirm", post(handlers::trial::confirm))
        .route("/api/v1/backstage/trial/:id/reject", post(handlers::trial::reject))
        
        // Announcement
        .route("/api/v1/backstage/announcement", get(handlers::announcement::list))
        .route("/api/v1/backstage/announcement", post(handlers::announcement::create))
        .route("/api/v1/backstage/announcement/:id", patch(handlers::announcement::update))
        .route("/api/v1/backstage/announcement/:id", delete(handlers::announcement::delete))
        
        // Payment
        .route("/api/v1/backstage/payment", get(handlers::payment::list))
        .route("/api/v1/backstage/payment/:id/confirm", post(handlers::payment::confirm))
        .route("/api/v1/backstage/payment/:id/reject", post(handlers::payment::reject))
        
        .layer(cors)
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 8833));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    
    axum::serve(listener, app).await.unwrap();
}