use axum::{
    extract::{State, Extension, Path},
    response::Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::Utc;

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Serialize)]
pub struct PaymentItem {
    pub id: String,
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(rename = "guildId")]
    pub guild_id: String,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    pub guild_name: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> Result<Json<Vec<PaymentItem>>, AppError> {
    let items = sqlx::query_as::<_, (Uuid, String, String, String, chrono::DateTime<Utc>, String)>(
        "SELECT p.id, p.type, p.guild_id, p.status, p.create_time, g.name
         FROM payment_apply p
         JOIN guild g ON p.guild_id = g.id
         WHERE p.status = 'PENDING'
         ORDER BY p.create_time DESC"
    )
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<PaymentItem> = items.iter().map(|p| {
        PaymentItem {
            id: p.0.to_string(),
            r#type: p.1.clone(),
            guild_id: p.2.to_string(),
            status: p.3.clone(),
            create_time: p.4.to_rfc3339(),
            guild_name: p.5.clone(),
        }
    }).collect();

    Ok(Json(result))
}

pub async fn confirm(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let payment = sqlx::query_as::<_, (String, String)>(
        "SELECT id, guild_id FROM payment_apply WHERE id = $1 AND status = 'PENDING'"
    )
    .bind(&id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Payment not found"))?;

    let tier = sqlx::query_as::<_, (String,)>(
        "SELECT tier FROM guild WHERE id = $1"
    )
    .bind(&payment.1)
    .fetch_one(&*state.db)
    .await?;

    let new_tier = match tier.0.as_str() {
        "TRIAL" => "NORMAL",
        "NORMAL" => "PREMIUM",
        "PREMIUM" => "ENTERPRISE",
        _ => "ENTERPRISE",
    };

    sqlx::query("UPDATE guild SET tier = $1 WHERE id = $2")
        .bind(new_tier)
        .bind(&payment.1)
        .execute(&*state.db)
        .await?;

    sqlx::query(
        "UPDATE payment_apply SET status = 'CONFIRM', confirm_time = NOW(), confirm_user = $1 WHERE id = $2"
    )
    .bind(&claims.sub)
    .bind(&id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Payment confirmed, tier upgraded" })))
}

pub async fn reject(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, AppError> {
    let reason = payload.get("reason").and_then(|v| v.as_str()).unwrap_or("Rejected");

    sqlx::query(
        "UPDATE payment_apply SET status = 'REJECT', reject_time = NOW(), reject_user = $1, reject_reason = $2 WHERE id = $3"
    )
    .bind(&claims.sub)
    .bind(reason)
    .bind(&id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Payment rejected" })))
}