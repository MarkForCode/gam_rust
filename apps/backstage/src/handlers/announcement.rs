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

#[derive(Debug, Serialize)]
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