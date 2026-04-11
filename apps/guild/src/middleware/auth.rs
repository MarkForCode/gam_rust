pub mod auth {
    use axum::{
        extract::Request,
        response::Response,
        middleware::Next,
    };
    use gam_shared::{error::AppError, jwt::Claims};

    pub async fn require_auth(
        request: Request,
        next: Next,
    ) -> Result<Response, AppError> {
        let auth_header = request
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "));

        let token = auth_header.ok_or_else(|| {
            AppError::unauthorized("Missing authorization header")
        })?;

        let claims = gam_shared::jwt::verify_token(token)
            .map_err(|e| AppError::unauthorized(format!("Invalid token: {}", e)))?;

        let mut req = request;
        req.extensions_mut().insert(claims);
        
        Ok(next.run(req).await)
    }
}

use axum::extract::Extension;
use gam_shared::error::AppError;
use gam_shared::jwt::Claims;

#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub account_id: String,
    pub guild_id: String,
    pub role: Option<String>,
}

pub async fn get_current_user(
    Extension(claims): Extension<Claims>,
) -> Result<CurrentUser, AppError> {
    Ok(CurrentUser {
        account_id: claims.sub,
        guild_id: claims.guild_id,
        role: claims.role,
    })
}