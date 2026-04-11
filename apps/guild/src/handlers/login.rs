use axum::{
    extract::State,
    response::Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use gam_shared::error::AppError;

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginRequest {
    pub guild: String,
    pub username: String,
    pub password: String,
    pub captcha: String,
    pub captcha_id: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub data: LoginData,
    pub status: String,
    #[serde(rename = "currentAuthority")]
    pub current_authority: String,
}

#[derive(Debug, Serialize)]
pub struct LoginData {
    #[serde(rename = "access_token")]
    pub access_token: String,
}

pub async fn get_captcha() -> &'static str {
    "TODO: Implement captcha generation"
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let guild = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, name FROM guild WHERE name = $1"
    )
    .bind(&payload.guild)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Guild not found"))?;

    let account = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, password, nickname FROM account WHERE guild_id = $1 AND username = $2 AND status = 'NORMAL'"
    )
    .bind(&guild.0)
    .bind(&payload.username)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::unauthorized("Invalid credentials"))?;

    let password_valid = bcrypt::verify(&payload.password, &account.1)
        .map_err(|e| AppError::internal(format!("Password verification failed: {}", e)))?;

    if !password_valid {
        return Err(AppError::unauthorized("Invalid credentials"));
    }

    let role_opt: Option<String> = sqlx::query_as::<_, (String,)>(
        "SELECT gr.name FROM guild_roles gr 
         JOIN account a ON a.custom_role_id = gr.id 
         WHERE gr.guild_id = $1 AND a.id = $2"
    )
    .bind(&guild.0)
    .bind(&account.0)
    .fetch_optional(&*state.db)
    .await?
    .map(|(r,)| r);

    tracing::debug!("Login for user {} in guild {}, role: {:?}", payload.username, payload.guild, role_opt);

    let token = gam_shared::jwt::create_token(
        account.0.to_string(),
        guild.0.to_string(),
        role_opt.clone(),
        vec![],
    ).map_err(|e| AppError::internal(format!("Failed to create token: {}", e)))?;

    let current_authority = role_opt.unwrap_or_else(|| "user".to_string());

    Ok(Json(LoginResponse {
        data: LoginData {
            access_token: token,
        },
        status: "ok".to_string(),
        current_authority,
    }))
}