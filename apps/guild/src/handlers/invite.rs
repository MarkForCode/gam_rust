use axum::{
    extract::{Path, State, Extension},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{Duration, Utc};

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize)]
pub struct CreateInviteDto {
    #[serde(rename = "inviteeEmail")]
    pub invitee_email: String,
    #[serde(rename = "type")]
    pub r#type: String,
}

#[derive(Debug, Deserialize)]
pub struct AcceptInviteDto {
    #[serde(rename = "inviteCode")]
    pub invite_code: String,
    pub username: String,
    pub nickname: String,
    pub password: String,
    pub email: String,
}

#[derive(Debug, Serialize)]
pub struct InviteItem {
    pub id: String,
    #[serde(rename = "inviteCode")]
    pub invite_code: String,
    #[serde(rename = "inviteeEmail")]
    pub invitee_email: String,
    #[serde(rename = "type")]
    pub r#type: String,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    #[serde(rename = "inviterId")]
    pub inviter_id: String,
}

#[derive(Debug, Serialize)]
pub struct InviteDetail {
    pub id: String,
    #[serde(rename = "inviteCode")]
    pub invite_code: String,
    #[serde(rename = "inviteeEmail")]
    pub invitee_email: String,
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    #[serde(rename = "inviterId")]
    pub inviter_id: String,
    pub inviter: InviterInfo,
}

#[derive(Debug, Serialize)]
pub struct InviterInfo {
    pub id: String,
    pub nickname: String,
    pub username: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Result<Json<Vec<InviteItem>>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let invites = sqlx::query_as::<_, (Uuid, String, String, String, String, chrono::DateTime<chrono::Utc>, String)>(
        "SELECT id, invite_code, invitee_email, type, status, create_time, inviter_id
         FROM guild_apply 
         WHERE channel_id IN (SELECT id FROM channel WHERE guild_id = $1)
           AND type = 'INVITE'
         ORDER BY create_time DESC
         LIMIT 50"
    )
    .bind(&guild_id)
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<InviteItem> = invites.iter().map(|i| {
        InviteItem {
            id: i.0.to_string(),
            invite_code: i.1.clone(),
            invitee_email: i.2.clone(),
            r#type: i.3.clone(),
            status: i.4.clone(),
            create_time: i.5.to_rfc3339(),
            inviter_id: i.6.clone(),
        }
    }).collect();

    Ok(Json(result))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateInviteDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let channel = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT id, platform_id FROM channel WHERE guild_id = $1 LIMIT 1"
    )
    .bind(&guild_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Channel not found"))?;

    let invite_code = uuid::Uuid::new_v4().to_string()[..8].to_string();

    let id: (Uuid,) = sqlx::query_as(
        "INSERT INTO guild_apply (channel_id, platform_id, invite_code, invitee_email, type, status) 
         VALUES ($1, $2, $3, $4, 'INVITE', 'PENDING') RETURNING id"
    )
    .bind(&channel.0)
    .bind(&channel.1)
    .bind(&invite_code)
    .bind(&payload.invitee_email)
    .fetch_one(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ 
        "id": id.0, 
        "inviteCode": invite_code,
        "success": true 
    })))
}

pub async fn accept(
    State(state): State<AppState>,
    Json(payload): Json<AcceptInviteDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let apply = sqlx::query_as::<_, (Uuid, String, Uuid, Uuid, String)>(
        "SELECT id, invitee_email, channel_id, platform_id, status 
         FROM guild_apply 
         WHERE invite_code = $1 AND type = 'INVITE'"
    )
    .bind(&payload.invite_code)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Invalid invite code"))?;

    if apply.4 != "PENDING" {
        return Err(AppError::bad_request("Invite already used or expired"));
    }

    if apply.1 != payload.email {
        return Err(AppError::bad_request("Email does not match invite"));
    }

    let hashed = bcrypt::hash(&payload.password, 10)
        .map_err(|e| AppError::internal(format!("Hash failed: {}", e)))?;

    let channel = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, guild_id FROM channel WHERE id = $1"
    )
    .bind(&apply.2)
    .fetch_one(&*state.db)
    .await?;

    sqlx::query(
        "INSERT INTO account (guild_id, channel_id, platform_id, username, nickname, password, email, status) 
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'NORMAL')"
    )
    .bind(&channel.1)
    .bind(&apply.2)
    .bind(&apply.3)
    .bind(&payload.username)
    .bind(&payload.nickname)
    .bind(&hashed)
    .bind(&payload.email)
    .execute(&*state.db)
    .await?;

    sqlx::query("UPDATE guild_apply SET status = 'CONFIRM' WHERE id = $1")
        .bind(&apply.0)
        .execute(&*state.db)
        .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Account created" })))
}

pub async fn get_by_code(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<InviteDetail>, AppError> {
    let apply = sqlx::query_as::<_, (Uuid, String, String, String, chrono::DateTime<chrono::Utc>, String, String, String)>(
        "SELECT ga.id, ga.invite_code, ga.invitee_email, ga.type, ga.create_time, ga.inviter_id,
                a.username, a.nickname
         FROM guild_apply ga
         LEFT JOIN account a ON ga.inviter_id = a.id
         WHERE ga.invite_code = $1 AND ga.type = 'INVITE'"
    )
    .bind(&code)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Invite not found"))?;

    Ok(Json(InviteDetail {
        id: apply.0.to_string(),
        invite_code: apply.1.clone(),
        invitee_email: apply.2.clone(),
        r#type: apply.3.clone(),
        create_time: apply.4.to_rfc3339(),
        inviter_id: apply.5.clone(),
        inviter: InviterInfo {
            id: apply.5.clone(),
            nickname: apply.7.clone(),
            username: apply.6.clone(),
        },
    }))
}