use serde::{Deserialize, Serialize};
use axum::{
    extract::State,
    response::Json,
};
use uuid::Uuid;

use crate::AppState;
use gam_shared::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub guild: String,
    pub username: String,
    pub password: String,
    pub captcha: String,
    pub captcha_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub data: LoginData,
    pub status: String,
    #[serde(rename = "currentAuthority")]
    pub current_authority: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginData {
    #[serde(rename = "access_token")]
    pub access_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub success: bool,
    pub message: String,
}

pub fn parse_login_response(body: &str) -> Result<LoginResponse, serde_json::Error> {
    serde_json::from_str(body)
}

pub fn parse_error_response(body: &str) -> Result<ErrorResponse, serde_json::Error> {
    serde_json::from_str(body)
}

pub async fn get_captcha() -> &'static str {
    "TODO"
}

#[allow(dead_code)]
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

    let token = gam_shared::jwt::create_token(
        account.0.to_string(),
        guild.0.to_string(),
        role_opt.clone(),
        vec![],
    ).map_err(|e| gam_shared::error::AppError::internal(format!("Failed to create token: {}", e)))?;

    let current_authority = role_opt.unwrap_or_else(|| "user".to_string());

    Ok(axum::Json(LoginResponse {
        data: LoginData {
            access_token: token,
        },
        status: "ok".to_string(),
        current_authority,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_login_request_serialization() {
        let request = LoginRequest {
            guild: "Test Guild".to_string(),
            username: "testuser".to_string(),
            password: "password123".to_string(),
            captcha: "1234".to_string(),
            captcha_id: "abc123".to_string(),
        };

        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("Test Guild"));
        assert!(json.contains("testuser"));
    }

    #[test]
    fn test_login_request_deserialization() {
        let json = r#"{
            "guild": "My Guild",
            "username": "user1",
            "password": "pass",
            "captcha": "1234",
            "captcha_id": "xyz"
        }"#;

        let request: LoginRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.guild, "My Guild");
        assert_eq!(request.username, "user1");
    }

    #[test]
    fn test_login_response_serialization() {
        let response = LoginResponse {
            data: LoginData {
                access_token: "token123".to_string(),
            },
            status: "ok".to_string(),
            current_authority: "admin".to_string(),
        };

        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("token123"));
        assert!(json.contains("ok"));
    }

    #[test]
    fn test_error_response() {
        let error = ErrorResponse {
            success: false,
            message: "Not found".to_string(),
        };

        let json = serde_json::to_string(&error).unwrap();
        assert!(json.contains("false"));
        assert!(json.contains("Not found"));
    }

    #[test]
    fn test_parse_login_response() {
        let json = r#"{
            "data": { "access_token": "abc123" },
            "status": "ok",
            "currentAuthority": "user"
        }"#;

        let response = parse_login_response(json).unwrap();
        assert_eq!(response.data.access_token, "abc123");
        assert_eq!(response.status, "ok");
    }

    #[test]
    fn test_parse_error_response() {
        let json = r#"{
            "success": false,
            "message": "Unauthorized"
        }"#;

        let error = parse_error_response(json).unwrap();
        assert!(!error.success);
        assert_eq!(error.message, "Unauthorized");
    }

    // Test helper functions
    pub fn parse_login_response(body: &str) -> Result<LoginResponse, serde_json::Error> {
        serde_json::from_str(body)
    }

    pub fn parse_error_response(body: &str) -> Result<ErrorResponse, serde_json::Error> {
        serde_json::from_str(body)
    }
}
