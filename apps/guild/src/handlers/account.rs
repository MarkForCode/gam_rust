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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_params_defaults() {
        let params = QueryParams {
            current: None,
            page_size: None,
            nickname: None,
            status: None,
        };
        
        assert!(params.nickname.is_none());
        assert_eq!(params.page_size, None);
    }

    #[test]
    fn test_query_params_with_values() {
        let json = r#"{
            "current": 1,
            "pageSize": 20,
            "nickname": "admin",
            "status": "NORMAL"
        }"#;
        
        let params: QueryParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.current, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.nickname, Some("admin".to_string()));
        assert_eq!(params.status, Some("NORMAL".to_string()));
    }

    #[test]
    fn test_set_role_request_with_role() {
        let json = r#"{
            "customRoleId": "role-123"
        }"#;
        
        let request: SetRoleRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.custom_role_id, Some("role-123".to_string()));
    }

    #[test]
    fn test_set_role_request_remove_role() {
        let json = r#"{
            "customRoleId": null
        }"#;
        
        let request: SetRoleRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.custom_role_id, None);
    }

    #[test]
    fn test_account_item_serialization() {
        let item = AccountItem {
            id: "acc-001".to_string(),
            username: "commander".to_string(),
            nickname: "Commander Alpha".to_string(),
            avatar: Some("avatar.png".to_string()),
            email: "commander@example.com".to_string(),
            status: "NORMAL".to_string(),
            custom_role_id: Some("role-admin".to_string()),
            create_time: "2024-01-01T00:00:00Z".to_string(),
            active_time: Some("2024-01-10T12:00:00Z".to_string()),
        };
        
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("acc-001"));
        assert!(json.contains("commander"));
        assert!(json.contains("customRoleId"));
    }

    #[test]
    fn test_account_item_without_role() {
        let item = AccountItem {
            id: "acc-002".to_string(),
            username: "soldier".to_string(),
            nickname: "Soldier One".to_string(),
            avatar: None,
            email: "soldier@example.com".to_string(),
            status: "NORMAL".to_string(),
            custom_role_id: None,
            create_time: "2024-01-02T00:00:00Z".to_string(),
            active_time: None,
        };
        
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("customRoleId\":null"));
    }
}