use axum::{
    extract::State,
    response::Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use gam_shared::error::AppError;

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    pub captcha: String,
    pub captcha_id: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub data: LoginData,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct LoginData {
    #[serde(rename = "access_token")]
    pub access_token: String,
}

pub async fn get_captcha() -> &'static str {
    "TODO: Implement captcha"
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let manager = sqlx::query_as::<_, (Uuid, String, String, String)>(
        "SELECT id, name, password, role FROM backstage_manager WHERE name = $1 AND status = 'NORMAL'"
    )
    .bind(&payload.username)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::unauthorized("Invalid credentials"))?;

    let password_valid = bcrypt::verify(&payload.password, &manager.2)
        .map_err(|e| AppError::internal(format!("Password verification failed: {}", e)))?;

    if !password_valid {
        return Err(AppError::unauthorized("Invalid credentials"));
    }

    let permissions = match manager.3.as_str() {
        "ROOT" => vec!["*".to_string()],
        "OPERATOR" => vec!["read".to_string(), "write".to_string()],
        _ => vec!["read".to_string()],
    };

    let token = gam_shared::jwt::create_token(
        manager.0.to_string(),
        String::new(),
        Some(manager.3),
        permissions,
    ).map_err(|e| AppError::internal(format!("Failed to create token: {}", e)))?;

    sqlx::query("UPDATE backstage_manager SET last_login_time = NOW() WHERE id = $1")
        .bind(&manager.0)
        .execute(&*state.db)
        .await?;

    Ok(Json(LoginResponse {
        data: LoginData { access_token: token },
        status: "ok".to_string(),
    }))
}