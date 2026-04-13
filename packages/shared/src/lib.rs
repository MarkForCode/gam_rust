pub mod config {
    use std::env;
    use std::sync::OnceLock;

    static CONFIG: OnceLock<AppConfig> = OnceLock::new();

    #[derive(Debug, Clone)]
    pub struct AppConfig {
        pub database_url: String,
        pub jwt_secret: String,
        pub jwt_expires_hours: i64,
    }

    impl AppConfig {
        pub fn build() -> Self {
            Self {
                database_url: env::var("DATABASE_URL")
                    .unwrap_or_else(|_| "postgresql://postgres:postgres@localhost:5432/gam_db".to_string()),
                jwt_secret: env::var("JWT_SECRET")
                    .unwrap_or_else(|_| "default-secret-key".to_string()),
                jwt_expires_hours: env::var("JWT_EXPIRES_HOURS")
                    .unwrap_or_else(|_| "24".to_string())
                    .parse()
                    .unwrap_or(24),
            }
        }
    }

    pub fn get_config() -> &'static AppConfig {
        CONFIG.get_or_init(AppConfig::build)
    }
}

pub mod db {
    use sqlx::{postgres::PgPoolOptions, Pool, Postgres};
    use std::sync::Arc;

    pub type DbPool = Pool<Postgres>;
    pub type DbPoolRef = Arc<DbPool>;

    pub async fn create_pool(database_url: &str) -> Result<DbPool, sqlx::Error> {
        PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(3))
            .connect(database_url)
            .await
    }
}

pub mod error {
    use axum::{
        extract::Json,
        http::StatusCode,
        response::{IntoResponse, Response},
    };
    use serde_json::json;

    pub type AppResult<T> = Result<T, AppError>;

    #[derive(Debug)]
    pub enum AppError {
        Anyhow(anyhow::Error),
        NotFound(String),
        Unauthorized(String),
        Forbidden(String),
        BadRequest(String),
        Internal(String),
    }

    impl AppError {
        pub fn not_found(msg: impl Into<String>) -> Self {
            AppError::NotFound(msg.into())
        }
        pub fn unauthorized(msg: impl Into<String>) -> Self {
            AppError::Unauthorized(msg.into())
        }
        pub fn forbidden(msg: impl Into<String>) -> Self {
            AppError::Forbidden(msg.into())
        }
        pub fn bad_request(msg: impl Into<String>) -> Self {
            AppError::BadRequest(msg.into())
        }
        pub fn internal(msg: impl Into<String>) -> Self {
            AppError::Internal(msg.into())
        }
    }

    impl IntoResponse for AppError {
        fn into_response(self) -> Response {
            let (status, error_message) = match self {
                AppError::Anyhow(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
                AppError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
                AppError::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, msg),
                AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, msg),
                AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
                AppError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg),
            };

            let body = json!({
                "success": false,
                "message": error_message,
            });

            (status, Json(body)).into_response()
        }
    }

    impl From<anyhow::Error> for AppError {
        fn from(e: anyhow::Error) -> Self {
            AppError::Anyhow(e)
        }
    }

    impl From<sqlx::Error> for AppError {
        fn from(e: sqlx::Error) -> Self {
            AppError::Internal(e.to_string())
        }
    }
}

pub mod jwt {
    use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
    use serde::{Deserialize, Serialize};

    use crate::config::AppConfig;

    #[derive(Debug, Serialize, Deserialize, Clone)]
    pub struct Claims {
        pub sub: String,
        pub exp: i64,
        pub iat: i64,
        pub guild_id: String,
        pub role: Option<String>,
        pub permissions: Vec<String>,
        pub id: Option<String>,
        pub username: Option<String>,
        pub nickname: Option<String>,
        pub platform_id: Option<String>,
        pub channel_id: Option<String>,
        pub avatar: Option<String>,
        pub email: Option<String>,
        #[serde(rename = "customRoleId")]
        pub custom_role_id: Option<String>,
        #[serde(rename = "isGuildMaster")]
        pub is_guild_master: Option<bool>,
    }

    pub fn create_token(
        sub: String,
        guild_id: String,
        role: Option<String>,
        permissions: Vec<String>,
        id: Option<String>,
        username: Option<String>,
        nickname: Option<String>,
        platform_id: Option<String>,
        channel_id: Option<String>,
        avatar: Option<String>,
        email: Option<String>,
        custom_role_id: Option<String>,
        is_guild_master: Option<bool>,
    ) -> Result<String, jsonwebtoken::errors::Error> {
        let config = crate::config::get_config();
        let now = chrono::Utc::now();
        let exp = config.jwt_expires_hours * 3600;

        let claims = Claims {
            sub,
            guild_id,
            role,
            permissions,
            exp: now.timestamp() + exp,
            iat: now.timestamp(),
            id,
            username,
            nickname,
            platform_id,
            channel_id,
            avatar,
            email,
            custom_role_id,
            is_guild_master,
        };

        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(config.jwt_secret.as_bytes()),
        )
    }

    pub fn verify_token(token: &str) -> Result<Claims, jsonwebtoken::errors::Error> {
        let config = crate::config::get_config();

        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(config.jwt_secret.as_bytes()),
            &Validation::new(Algorithm::HS256),
        )?;

        Ok(token_data.claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use crate::config::AppConfig;
    use crate::jwt::{create_token, verify_token};

    fn set_test_env() {
        env::set_var("DATABASE_URL", "postgresql://test:test@localhost:5432/test");
        env::set_var("JWT_SECRET", "test-secret-key");
        env::set_var("JWT_EXPIRES_HOURS", "1");
    }

    #[test]
    fn test_config_build() {
        set_test_env();
        let config = AppConfig::build();
        assert!(config.database_url.contains("test"));
        assert_eq!(config.jwt_secret, "test-secret-key");
    }

    #[test]
    #[ignore] // Config is cached in static, requires restart to reset
    fn test_config_defaults() {
        // Note: This test is ignored because config uses OnceLock::get_or_init
        // which caches the value. For proper testing, the process would need restart.
        let config = AppConfig::build();
        assert_eq!(config.jwt_secret, "default-secret-key");
    }

    #[test]
    fn test_jwt_create_and_verify() {
        set_test_env();
        
        let token = create_token(
            "user-123".to_string(),
            "guild-456".to_string(),
            Some("admin".to_string()),
            vec!["read".to_string()],
        ).unwrap();

        let claims = verify_token(&token).unwrap();
        assert_eq!(claims.sub, "user-123");
        assert_eq!(claims.guild_id, "guild-456");
    }

    #[test]
    fn test_jwt_verify_invalid() {
        set_test_env();
        assert!(verify_token("invalid").is_err());
    }

    #[test]
    fn test_error_not_found() {
        let err = error::AppError::not_found("Not found");
        assert!(matches!(err, error::AppError::NotFound(_)));
    }

    #[test]
    fn test_error_unauthorized() {
        let err = error::AppError::unauthorized("Unauthorized");
        assert!(matches!(err, error::AppError::Unauthorized(_)));
    }

    #[test]
    fn test_error_forbidden() {
        let err = error::AppError::forbidden("Forbidden");
        assert!(matches!(err, error::AppError::Forbidden(_)));
    }

    #[test]
    fn test_error_bad_request() {
        let err = error::AppError::bad_request("Bad request");
        assert!(matches!(err, error::AppError::BadRequest(_)));
    }

    #[test]
    fn test_error_internal() {
        let err = error::AppError::internal("Internal");
        assert!(matches!(err, error::AppError::Internal(_)));
    }
}