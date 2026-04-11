use axum::{
    extract::{Path, State, Extension},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize)]
pub struct CreateRoleDto {
    pub name: String,
    pub description: Option<String>,
    #[serde(rename = "isDefault")]
    pub is_default: Option<bool>,
    pub permissions: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoleDto {
    pub name: Option<String>,
    pub description: Option<String>,
    #[serde(rename = "isDefault")]
    pub is_default: Option<bool>,
    pub permissions: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct RoleItem {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    #[serde(rename = "isDefault")]
    pub is_default: bool,
    #[serde(rename = "createTime")]
    pub create_time: String,
    #[serde(rename = "createdBy")]
    pub created_by: String,
    pub permissions: Vec<String>,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Result<Json<Vec<RoleItem>>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let roles = sqlx::query_as::<_, (Uuid, String, Option<String>, bool, chrono::DateTime<chrono::Utc>, String)>(
        "SELECT id, name, description, is_default, create_time, created_by 
         FROM guild_roles 
         WHERE guild_id = $1
         ORDER BY create_time DESC"
    )
    .bind(&guild_id)
    .fetch_all(&*state.db)
    .await?;

    let mut result: Vec<RoleItem> = Vec::new();
    for r in roles {
        let perms: Vec<String> = sqlx::query_scalar(
            "SELECT permission FROM role_permission WHERE role_id = $1"
        )
        .bind(&r.0)
        .fetch_all(&*state.db)
        .await?;

        result.push(RoleItem {
            id: r.0.to_string(),
            name: r.1.clone(),
            description: r.2.clone(),
            is_default: r.3,
            create_time: r.4.to_rfc3339(),
            created_by: r.5.clone(),
            permissions: perms,
        });
    }

    Ok(Json(result))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateRoleDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let existing = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM guild_roles WHERE guild_id = $1 AND name = $2"
    )
    .bind(&guild_id)
    .bind(&payload.name)
    .fetch_optional(&*state.db)
    .await?;

    if existing.is_some() {
        return Err(AppError::bad_request("Role already exists"));
    }

    let is_default = payload.is_default.unwrap_or(false);

    if is_default {
        sqlx::query("UPDATE guild_roles SET is_default = false WHERE guild_id = $1 AND is_default = true")
            .bind(&guild_id)
            .execute(&*state.db)
            .await?;
    }

    let role_id: (Uuid,) = sqlx::query_as(
        "INSERT INTO guild_roles (guild_id, name, description, is_default, created_by) 
         VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind(&guild_id)
    .bind(&payload.name)
    .bind(&payload.description)
    .bind(&is_default)
    .bind(&claims.sub)
    .fetch_one(&*state.db)
    .await?;

    if let Some(perms) = payload.permissions {
        for perm in perms {
            sqlx::query("INSERT INTO role_permission (role_id, permission) VALUES ($1, $2)")
                .bind(&role_id.0)
                .bind(&perm)
                .execute(&*state.db)
                .await?;
        }
    }

    Ok(Json(serde_json::json!({ "id": role_id.0, "success": true })))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateRoleDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let role_id = Uuid::parse_str(&id)
        .map_err(|_| AppError::bad_request("Invalid role ID"))?;

    let role = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, name FROM guild_roles WHERE id = $1 AND guild_id = $2"
    )
    .bind(&role_id)
    .bind(&guild_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Role not found"))?;

    if let Some(name) = payload.name {
        if name != role.1 {
            let existing = sqlx::query_as::<_, (Uuid,)>(
                "SELECT id FROM guild_roles WHERE guild_id = $1 AND name = $2 AND id != $3"
            )
            .bind(&guild_id)
            .bind(&name)
            .bind(&role_id)
            .fetch_optional(&*state.db)
            .await?;

            if existing.is_some() {
                return Err(AppError::bad_request("Role name already exists"));
            }
        }
        sqlx::query("UPDATE guild_roles SET name = $1 WHERE id = $2")
            .bind(&name)
            .bind(&role_id)
            .execute(&*state.db)
            .await?;
    }

    if let Some(description) = payload.description {
        sqlx::query("UPDATE guild_roles SET description = $1 WHERE id = $2")
            .bind(&description)
            .bind(&role_id)
            .execute(&*state.db)
            .await?;
    }

    if let Some(is_default) = payload.is_default {
        if is_default {
            sqlx::query("UPDATE guild_roles SET is_default = false WHERE guild_id = $1 AND is_default = true")
                .bind(&guild_id)
                .execute(&*state.db)
                .await?;
        }
        sqlx::query("UPDATE guild_roles SET is_default = $1 WHERE id = $2")
            .bind(is_default)
            .bind(&role_id)
            .execute(&*state.db)
            .await?;
    }

    if let Some(perms) = payload.permissions {
        sqlx::query("DELETE FROM role_permission WHERE role_id = $1")
            .bind(&role_id)
            .execute(&*state.db)
            .await?;

        for perm in perms {
            sqlx::query("INSERT INTO role_permission (role_id, permission) VALUES ($1, $2)")
                .bind(&role_id)
                .bind(&perm)
                .execute(&*state.db)
                .await?;
        }
    }

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let role_id = Uuid::parse_str(&id)
        .map_err(|_| AppError::bad_request("Invalid role ID"))?;

    let role = sqlx::query_as::<_, (bool,)>(
        "SELECT is_default FROM guild_roles WHERE id = $1 AND guild_id = $2"
    )
    .bind(&role_id)
    .bind(&guild_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Role not found"))?;

    if role.0 {
        return Err(AppError::forbidden("Cannot delete default role"));
    }

    let members: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM account WHERE custom_role_id = $1"
    )
    .bind(&role_id)
    .fetch_one(&*state.db)
    .await?;

    if members.0 > 0 {
        return Err(AppError::bad_request("Cannot delete role that has members"));
    }

    sqlx::query("DELETE FROM role_permission WHERE role_id = $1")
        .bind(&role_id)
        .execute(&*state.db)
        .await?;

    sqlx::query("DELETE FROM guild_roles WHERE id = $1")
        .bind(&role_id)
        .execute(&*state.db)
        .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_role_dto_deserialization() {
        let json = r#"{
            "name": "Admin",
            "description": "Administrator role",
            "isDefault": false,
            "permissions": ["read", "write", "delete"]
        }"#;
        
        let dto: CreateRoleDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.name, "Admin");
        assert_eq!(dto.description, Some("Administrator role".to_string()));
        assert_eq!(dto.is_default, Some(false));
        assert_eq!(dto.permissions, Some(vec!["read".to_string(), "write".to_string(), "delete".to_string()]));
    }

    #[test]
    fn test_create_role_dto_minimal() {
        let json = r#"{"name": "Member"}"#;
        
        let dto: CreateRoleDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.name, "Member");
        assert!(dto.description.is_none());
    }

    #[test]
    fn test_update_role_dto_partial() {
        let json = r#"{"description": "Updated description"}"#;
        
        let dto: UpdateRoleDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.description, Some("Updated description".to_string()));
    }

    #[test]
    fn test_role_item_serialization() {
        let item = RoleItem {
            id: "role-001".to_string(),
            name: "Moderator".to_string(),
            description: Some("Moderator role".to_string()),
            is_default: false,
            create_time: "2024-01-01T00:00:00Z".to_string(),
            created_by: "admin-123".to_string(),
            permissions: vec!["read".to_string(), "write".to_string()],
        };
        
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("Moderator"));
        assert!(json.contains("permissions"));
    }
}