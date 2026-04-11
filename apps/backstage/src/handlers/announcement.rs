use axum::{
    extract::{State, Extension, Path},
    response::Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::Utc;

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize)]
pub struct CreateAnnouncementDto {
    pub title: String,
    pub content: String,
    pub status: Option<String>,
    #[serde(rename = "expireTime")]
    pub expire_time: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AnnouncementItem {
    pub id: String,
    pub title: String,
    pub content: String,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    #[serde(rename = "createUser")]
    pub create_user: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> Result<Json<Vec<AnnouncementItem>>, AppError> {
    let items = sqlx::query_as::<_, (Uuid, String, String, String, chrono::DateTime<Utc>, String)>(
        "SELECT id, title, content, status, create_time, create_user FROM backstage_announcement ORDER BY create_time DESC"
    )
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<AnnouncementItem> = items.iter().map(|a| {
        AnnouncementItem {
            id: a.0.to_string(),
            title: a.1.clone(),
            content: a.2.clone(),
            status: a.3.clone(),
            create_time: a.4.to_rfc3339(),
            create_user: a.5.clone(),
        }
    }).collect();

    Ok(Json(result))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateAnnouncementDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let expire = payload.expire_time.as_ref().map(|t| t.clone());

    let id = sqlx::query_as::<_, (Uuid,)>(
        "INSERT INTO backstage_announcement (title, content, status, create_user, expire_time) 
         VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind(&payload.title)
    .bind(&payload.content)
    .bind(&payload.status.unwrap_or_else(|| "CONFIRM".to_string()))
    .bind(&claims.sub)
    .bind(&expire)
    .fetch_one(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "id": id.0, "success": true })))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<CreateAnnouncementDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let expire = payload.expire_time.as_ref().map(|t| t.clone());

    sqlx::query(
        "UPDATE backstage_announcement SET title = $1, content = $2, status = $3, expire_time = $4 WHERE id = $5"
    )
    .bind(&payload.title)
    .bind(&payload.content)
    .bind(&payload.status.unwrap_or_else(|| "CONFIRM".to_string()))
    .bind(&expire)
    .bind(&id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    sqlx::query("DELETE FROM backstage_announcement WHERE id = $1")
        .bind(&id)
        .execute(&*state.db)
        .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_announcement_dto_deserialization() {
        let json = r#"{
            "title": "Important Update",
            "content": "System maintenance tomorrow",
            "status": "DRAFT"
        }"#;
        let dto: CreateAnnouncementDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.title, "Important Update");
        assert_eq!(dto.content, "System maintenance tomorrow");
        assert_eq!(dto.status, Some("DRAFT".to_string()));
    }

    #[test]
    fn test_create_announcement_dto_defaults() {
        let json = r#"{
            "title": "Hello",
            "content": "World"
        }"#;
        let dto: CreateAnnouncementDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.title, "Hello");
        assert_eq!(dto.content, "World");
        assert_eq!(dto.status, None);
        assert_eq!(dto.expire_time, None);
    }

    #[test]
    fn test_create_announcement_dto_with_expire_time() {
        let json = r#"{
            "title": "Limited",
            "content": "This expires",
            "expireTime": "2026-12-31T23:59:59Z"
        }"#;
        let dto: CreateAnnouncementDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.expire_time, Some("2026-12-31T23:59:59Z".to_string()));
    }

    #[test]
    fn test_announcement_item_serialization() {
        let item = AnnouncementItem {
            id: "ann-123".to_string(),
            title: "Test Announcement".to_string(),
            content: "Test content".to_string(),
            status: "CONFIRM".to_string(),
            create_time: "2026-04-11T10:00:00Z".to_string(),
            create_user: "admin".to_string(),
        };
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("ann-123"));
        assert!(json.contains("createTime"));
        assert!(json.contains("createUser"));
    }

    #[test]
    fn test_announcement_item_fields() {
        let item = AnnouncementItem {
            id: "test-id".to_string(),
            title: "Notice".to_string(),
            content: "Details here".to_string(),
            status: "DRAFT".to_string(),
            create_time: "2026-01-01T00:00:00Z".to_string(),
            create_user: "root".to_string(),
        };
        assert_eq!(item.status, "DRAFT");
        assert_eq!(item.create_user, "root");
    }

    #[test]
    fn test_announcement_item_deserialization() {
        let json = r#"{
            "id": "xyz789",
            "title": "New Post",
            "content": "Hello world",
            "status": "CONFIRM",
            "createTime": "2026-04-11T12:00:00Z",
            "createUser": "admin"
        }"#;
        let item: AnnouncementItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.id, "xyz789");
        assert_eq!(item.title, "New Post");
        assert_eq!(item.create_user, "admin");
    }
}