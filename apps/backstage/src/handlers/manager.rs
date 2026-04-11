use axum::{
    extract::{State, Extension, Path},
    response::Json,
};
use uuid::Uuid;
use serde::{Deserialize, Serialize};

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize)]
pub struct CreateManagerDto {
    pub name: String,
    pub password: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateManagerDto {
    pub password: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ManagerItem {
    pub id: String,
    pub name: String,
    pub role: String,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> Result<Json<Vec<ManagerItem>>, AppError> {
    let managers = sqlx::query_as::<_, (Uuid, String, String, String, chrono::DateTime<chrono::Utc>)>(
        "SELECT id, name, role, status, create_time FROM backstage_manager ORDER BY create_time DESC"
    )
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<ManagerItem> = managers.iter().map(|m| {
        ManagerItem {
            id: m.0.to_string(),
            name: m.1.clone(),
            role: m.2.clone(),
            status: m.3.clone(),
            create_time: m.4.to_rfc3339(),
        }
    }).collect();

    Ok(Json(result))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateManagerDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    if claims.role.as_deref() != Some("ROOT") {
        return Err(AppError::forbidden("Only ROOT can create managers"));
    }

    let hashed = bcrypt::hash(&payload.password, 10)
        .map_err(|e| AppError::internal(format!("Hash failed: {}", e)))?;

    let id = sqlx::query_as::<_, (Uuid,)>(
        "INSERT INTO backstage_manager (name, password, role, status, external_id) 
         VALUES ($1, $2, $3, 'NORMAL, gen_random_uuid()) RETURNING id"
    )
    .bind(&payload.name)
    .bind(&hashed)
    .bind(&payload.role)
    .fetch_one(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "id": id.0, "success": true })))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateManagerDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    if claims.role.as_deref() != Some("ROOT") {
        return Err(AppError::forbidden("Only ROOT can update managers"));
    }

    let mut updates = Vec::new();
    
    if let Some(ref password) = payload.password {
        let hashed = bcrypt::hash(password, 10)
            .map_err(|e| AppError::internal(format!("Hash failed: {}", e)))?;
        updates.push(format!("password = '{}'", hashed));
    }
    if let Some(ref status) = payload.status {
        updates.push(format!("status = '{}'", status));
    }

    if updates.is_empty() {
        return Err(AppError::bad_request("No fields to update"));
    }

    let query = format!("UPDATE backstage_manager SET {} WHERE id = $1", updates.join(", "));
    
    sqlx::query(&query)
        .bind(&id)
        .execute(&*state.db)
        .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    if claims.role.as_deref() != Some("ROOT") {
        return Err(AppError::forbidden("Only ROOT can delete managers"));
    }

    sqlx::query("DELETE FROM backstage_manager WHERE id = $1")
        .bind(&id)
        .execute(&*state.db)
        .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_manager_dto_deserialization() {
        let json = r#"{
            "name": "new_admin",
            "password": "pass123",
            "role": "OPERATOR"
        }"#;
        let dto: CreateManagerDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.name, "new_admin");
        assert_eq!(dto.password, "pass123");
        assert_eq!(dto.role, "OPERATOR");
    }

    #[test]
    fn test_update_manager_dto_partial() {
        let json = r#"{
            "password": "newpass"
        }"#;
        let dto: UpdateManagerDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.password, Some("newpass".to_string()));
        assert_eq!(dto.status, None);
    }

    #[test]
    fn test_update_manager_dto_with_status() {
        let json = r#"{
            "password": "newpass",
            "status": "DISABLED"
        }"#;
        let dto: UpdateManagerDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.password, Some("newpass".to_string()));
        assert_eq!(dto.status, Some("DISABLED".to_string()));
    }

    #[test]
    fn test_manager_item_serialization() {
        let item = ManagerItem {
            id: "uuid-123".to_string(),
            name: "admin".to_string(),
            role: "ROOT".to_string(),
            status: "NORMAL".to_string(),
            create_time: "2026-01-01T00:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("uuid-123"));
        assert!(json.contains("createTime"));
    }

    #[test]
    fn test_manager_item_fields() {
        let item = ManagerItem {
            id: "test-id".to_string(),
            name: "testuser".to_string(),
            role: "OPERATOR".to_string(),
            status: "ACTIVE".to_string(),
            create_time: "2026-04-11T12:00:00Z".to_string(),
        };
        assert_eq!(item.id, "test-id");
        assert_eq!(item.name, "testuser");
        assert_eq!(item.role, "OPERATOR");
    }
}