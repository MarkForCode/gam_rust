use axum::{
    extract::{Path, Query, State, Extension},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize)]
pub struct QueryParams {
    #[serde(rename = "current")]
    pub current: Option<i32>,
    #[serde(rename = "pageSize")]
    pub page_size: Option<i32>,
    pub nickname: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetRoleRequest {
    #[serde(rename = "customRoleId")]
    pub custom_role_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AccountItem {
    pub id: String,
    pub username: String,
    pub nickname: String,
    pub avatar: Option<String>,
    pub email: String,
    pub status: String,
    #[serde(rename = "customRoleId")]
    pub custom_role_id: Option<String>,
    #[serde(rename = "createTime")]
    pub create_time: String,
    #[serde(rename = "activeTime")]
    pub active_time: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<QueryParams>,
) -> Result<Json<Vec<AccountItem>>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let limit = params.page_size.unwrap_or(50);

    let accounts = sqlx::query_as::<_, (Uuid, String, String, Option<String>, String, String, Option<String>, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>)>(
        "SELECT id, username, nickname, avatar, email, status, custom_role_id, create_time, active_time 
         FROM account 
         WHERE guild_id = $1 
           AND ($2::text IS NULL OR nickname LIKE '%' || $2::text || '%')
           AND ($3::text IS NULL OR status = $3::text)
         ORDER BY create_time DESC
         LIMIT $4"
    )
    .bind(&guild_id)
    .bind(&params.nickname)
    .bind(&params.status)
    .bind(&limit)
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<AccountItem> = accounts.iter().map(|a| {
        AccountItem {
            id: a.0.to_string(),
            username: a.1.clone(),
            nickname: a.2.clone(),
            avatar: a.3.clone(),
            email: a.4.clone(),
            status: a.5.clone(),
            custom_role_id: a.6.as_ref().map(|s| s.to_string()),
            create_time: a.7.to_rfc3339(),
            active_time: a.8.map(|t| t.to_rfc3339()),
        }
    }).collect();

    Ok(Json(result))
}

pub async fn set_role(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<SetRoleRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let account_id = Uuid::parse_str(&id)
        .map_err(|_| AppError::bad_request("Invalid account ID"))?;

    let account = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, guild_id FROM account WHERE id = $1"
    )
    .bind(&account_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Account not found"))?;

    if account.1 != guild_id.to_string() {
        return Err(AppError::forbidden("Account does not belong to this guild"));
    }

    let role_id = payload.custom_role_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());

    if let Some(rid) = role_id {
        let role = sqlx::query_as::<_, (Uuid,)>(
            "SELECT id FROM guild_roles WHERE id = $1 AND guild_id = $2"
        )
        .bind(&rid)
        .bind(&guild_id)
        .fetch_optional(&*state.db)
        .await?
        .ok_or_else(|| AppError::not_found("Role not found"))?;

        sqlx::query("UPDATE account SET custom_role_id = $1 WHERE id = $2")
            .bind(&rid)
            .bind(&account_id)
            .execute(&*state.db)
            .await?;
    } else {
        sqlx::query("UPDATE account SET custom_role_id = NULL WHERE id = $1")
            .bind(&account_id)
            .execute(&*state.db)
            .await?;
    }

    Ok(Json(serde_json::json!({ "success": true })))
}