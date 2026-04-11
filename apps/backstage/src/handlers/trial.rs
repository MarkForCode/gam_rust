use axum::{
    extract::{State, Extension, Path},
    response::Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::Utc;

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize, Serialize)]
pub struct TrialItem {
    pub id: String,
    pub name: String,
    pub email: String,
    #[serde(rename = "platformId")]
    pub platform_id: String,
    #[serde(rename = "channelId")]
    pub channel_id: String,
    #[serde(rename = "guildName")]
    pub guild_name: String,
    #[serde(rename = "accountName")]
    pub account_name: String,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> Result<Json<Vec<TrialItem>>, AppError> {
    let trials = sqlx::query_as::<_, (Uuid, String, String, Uuid, Uuid, String, String, String, chrono::DateTime<Utc>)>(
        "SELECT id, name, email, platform_id, channel_id, guild_name, account_name, status, create_time 
         FROM trial_apply WHERE status = 'PENDING' ORDER BY create_time DESC"
    )
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<TrialItem> = trials.iter().map(|t| {
        TrialItem {
            id: t.0.to_string(),
            name: t.1.clone(),
            email: t.2.clone(),
            platform_id: t.3.to_string(),
            channel_id: t.4.to_string(),
            guild_name: t.5.clone(),
            account_name: t.6.clone(),
            status: t.7.clone(),
            create_time: t.8.to_rfc3339(),
        }
    }).collect();

    Ok(Json(result))
}

pub async fn confirm(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let trial = sqlx::query_as::<_, (String, Uuid, Uuid, String, String)>(
        "SELECT id, platform_id, channel_id, guild_name, account_name FROM trial_apply WHERE id = $1 AND status = 'PENDING'"
    )
    .bind(&id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Trial not found"))?;

    let channel = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM channel WHERE platform_id = $1 AND name = $2"
    )
    .bind(&trial.1)
    .bind(&trial.2)
    .fetch_optional(&*state.db)
    .await?;

    let (channel_id, _) = match channel {
        Some(c) => (c.0, false),
        None => {
            let new_channel = sqlx::query_as::<_, (Uuid,)>(
                "INSERT INTO channel (platform_id, name) VALUES ($1, $2) RETURNING id"
            )
            .bind(&trial.1)
            .bind(&trial.2)
            .fetch_one(&*state.db)
            .await?;
            (new_channel.0, true)
        }
    };

    let guild_id = sqlx::query_as::<_, (Uuid,)>(
        "INSERT INTO guild (name, channel_id, platform_id, status, tier, expire_time) 
         VALUES ($1, $2, $3, 'NORMAL', 'TRIAL', NOW() + INTERVAL '30 days') RETURNING id"
    )
    .bind(&trial.3)
    .bind(&channel_id)
    .bind(&trial.1)
    .fetch_one(&*state.db)
    .await?;

    let hashed = bcrypt::hash(&trial.4, 10)
        .map_err(|e| AppError::internal(format!("Hash failed: {}", e)))?;

    sqlx::query(
        "INSERT INTO account (guild_id, channel_id, platform_id, username, nickname, password, email, status) 
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'NORMAL')"
    )
    .bind(&guild_id.0)
    .bind(&channel_id)
    .bind(&trial.1)
    .bind(&trial.4)
    .bind(&trial.4)
    .bind(&hashed)
    .bind(format!("{}@example.com", trial.4))
    .execute(&*state.db)
    .await?;

    sqlx::query(
        "UPDATE trial_apply SET status = 'CONFIRM', confirm_time = NOW(), confirm_user = $1 WHERE id = $2"
    )
    .bind(&claims.sub)
    .bind(&id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Trial confirmed, guild created" })))
}

pub async fn reject(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, AppError> {
    let reason = payload.get("reason").and_then(|v| v.as_str()).unwrap_or("Rejected");

    sqlx::query(
        "UPDATE trial_apply SET status = 'REJECT', reject_time = NOW(), reject_user = $1, reject_reason = $2 WHERE id = $3"
    )
    .bind(&claims.sub)
    .bind(reason)
    .bind(&id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Trial rejected" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trial_item_serialization() {
        let item = TrialItem {
            id: "trial-123".to_string(),
            name: "John Doe".to_string(),
            email: "john@example.com".to_string(),
            platform_id: "platform-1".to_string(),
            channel_id: "channel-1".to_string(),
            guild_name: "Test Guild".to_string(),
            account_name: "john_doe".to_string(),
            status: "PENDING".to_string(),
            create_time: "2026-04-11T10:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("trial-123"));
        assert!(json.contains("platformId"));
        assert!(json.contains("channelId"));
    }

    #[test]
    fn test_trial_item_fields() {
        let item = TrialItem {
            id: "test-trial".to_string(),
            name: "Jane Doe".to_string(),
            email: "jane@example.com".to_string(),
            platform_id: "plat-1".to_string(),
            channel_id: "chan-1".to_string(),
            guild_name: "My Guild".to_string(),
            account_name: "jane_doe".to_string(),
            status: "CONFIRM".to_string(),
            create_time: "2026-01-01T00:00:00Z".to_string(),
        };
        assert_eq!(item.status, "CONFIRM");
        assert_eq!(item.guild_name, "My Guild");
    }

    #[test]
    fn test_trial_item_deserialization() {
        let json = r#"{
            "id": "abc123",
            "name": "Test User",
            "email": "test@test.com",
            "platformId": "plat-1",
            "channelId": "chan-1",
            "guildName": "Test Guild",
            "accountName": "testuser",
            "status": "PENDING",
            "createTime": "2026-04-11T12:00:00Z"
        }"#;
        let item: TrialItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.id, "abc123");
        assert_eq!(item.name, "Test User");
        assert_eq!(item.email, "test@test.com");
        assert_eq!(item.account_name, "testuser");
    }
}