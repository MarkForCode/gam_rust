use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use axum::{
    extract::State,
    extract::Query,
    response::{Json, IntoResponse, Response},
    http::{StatusCode, header},
};
use uuid::Uuid;
use std::sync::Arc;
use rand::Rng;
use redis::Client;

use crate::AppState;
use gam_shared::error::AppError;

const CAPTCHA_TTL: i64 = 300;

pub struct CaptchaStore {
    redis: Arc<Client>,
}

impl CaptchaStore {
    pub fn new(redis: Client) -> Self {
        Self {
            redis: Arc::new(redis),
        }
    }

    pub fn generate(&self) -> (String, String) {
        let mut rng = rand::thread_rng();
        let code: String = (0..4)
            .map(|_| (rng.gen_range(0..10) + b'0') as char)
            .collect();
        
        let id = Uuid::new_v4().to_string();
        let key = format!("captcha:{}", id);
        let redis = self.redis.clone();
        let code_clone = code.clone();
        
        std::thread::spawn(move || {
            if let Ok(mut con) = redis.get_connection() {
                let _: redis::RedisResult<()> = redis::cmd("SET")
                    .arg(&key)
                    .arg(&code_clone)
                    .arg("EX")
                    .arg(CAPTCHA_TTL)
                    .query(&mut con);
            }
        }).join().ok();
        
        let base64 = generate_captcha_image(&code);
        
        (id, format!("data:image/png;base64,{}", base64))
    }

    pub fn generate_with_code(&self) -> (String, String) {
        let mut rng = rand::thread_rng();
        let code: String = (0..4)
            .map(|_| (rng.gen_range(0..10) + b'0') as char)
            .collect();
        
        let id = Uuid::new_v4().to_string();
        let key = format!("captcha:{}", id);
        let redis = self.redis.clone();
        let code_clone = code.clone();
        
        std::thread::spawn(move || {
            if let Ok(mut con) = redis.get_connection() {
                let _: redis::RedisResult<()> = redis::cmd("SET")
                    .arg(&key)
                    .arg(&code_clone)
                    .arg("EX")
                    .arg(CAPTCHA_TTL)
                    .query(&mut con);
            }
        }).join().ok();
        
        (id, code)
    }

    pub fn verify(&self, id: &str, code: &str) -> bool {
        let key = format!("captcha:{}", id);
        let redis = self.redis.clone();
        
        let result: std::result::Result<String, redis::RedisError> = std::thread::spawn(move || {
            redis.get_connection()
                .and_then(|mut con| {
                    redis::cmd("GET").arg(&key).query::<String>(&mut con)
                })
        }).join().unwrap_or(Err(redis::RedisError::from((redis::ErrorKind::ResponseError, "join error"))));
        
        if let Ok(stored) = result {
            stored.eq_ignore_ascii_case(code)
        } else {
            false
        }
    }

    pub fn get_code(&self, id: &str) -> Option<String> {
        let key = format!("captcha:{}", id);
        let redis = self.redis.clone();
        
        let result: std::result::Result<String, redis::RedisError> = std::thread::spawn(move || {
            redis.get_connection()
                .and_then(|mut con| {
                    redis::cmd("GET").arg(&key).query::<String>(&mut con)
                })
        }).join().unwrap_or(Err(redis::RedisError::from((redis::ErrorKind::ResponseError, "join error"))));
        
        result.ok()
    }
}

fn generate_captcha_image(code: &str) -> String {
    use captcha::{Captcha, Difficulty};
    use captcha::filters::{Noise, Wave};

    let chars: Vec<char> = code.chars().collect();
    let mut captcha = Captcha::new();
    captcha.add_chars(chars.len() as u32)
        .set_chars(&chars)
        .apply_filter(Noise::new(0.4))
        .apply_filter(Wave::new(2.0, 20.0).horizontal())
        .view(220, 120);

    let png_bytes = captcha.as_png().expect("PNG 產生失敗");
    base64::encode(png_bytes)
}

fn generate_captcha_image_bytes(code: &str) -> Vec<u8> {
    use captcha::{Captcha, Difficulty};
    use captcha::filters::{Noise, Wave};

    let chars: Vec<char> = code.chars().collect();
    let mut captcha = Captcha::new();
    captcha.add_chars(chars.len() as u32)
        .set_chars(&chars)
        .apply_filter(Noise::new(0.4))
        .apply_filter(Wave::new(2.0, 20.0).horizontal())
        .view(220, 120);

    captcha.as_png().expect("PNG 產生失敗")
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LoginRequest {
    #[schema(example = "4bd5ecd6-a537-4b22-9a42-a1e098b5d1a3")]
    pub guild_id: String,
    pub username: String,
    pub password: String,
    #[schema(example = "1234")]
    pub captcha: String,
    #[schema(example = "uuid-string")]
    pub captcha_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LoginResponse {
    pub data: LoginData,
    pub status: String,
    #[serde(rename = "currentAuthority")]
    pub current_authority: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LoginData {
    #[serde(rename = "access_token")]
    pub access_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ErrorResponse {
    pub success: bool,
    pub message: String,
}

#[derive(Serialize, ToSchema)]
struct CaptchaResponse {
    #[serde(rename = "captchaId")]
    captcha_id: String,
    captcha: String,
}

#[derive(Serialize, ToSchema)]
struct CaptchaCodeResponse {
    code: String,
    #[serde(rename = "codeId")]
    code_id: String,
}

pub async fn get_captcha(
    State(state): State<AppState>,
) -> impl IntoResponse {
    let (id, image) = state.captcha_store.generate();
    
    (StatusCode::OK, Json(CaptchaResponse {
        captcha_id: id,
        captcha: image,
    }))
}


pub async fn get_captcha_image(
    State(state): State<AppState>,
    Query(params): Query<CaptchaQuery>,
) -> Result<Response, AppError> {
    if let Some(code) = state.captcha_store.get_code(&params.id) {
        let png_bytes = generate_captcha_image_bytes(&code);
        Ok(Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .body(png_bytes.into())
            .unwrap())
    } else {
        Err(AppError::not_found("Captcha not found"))
    }
}

#[derive(Deserialize)]
pub struct CaptchaIdQuery {
    pub id: Option<String>,
}

pub async fn get_captcha_with_id(
    State(state): State<AppState>,
    Query(params): Query<CaptchaIdQuery>,
) -> Result<axum::response::Json<serde_json::Value>, AppError> {
    let (new_id, image) = if let Some(id) = params.id {
        if let Some(code) = state.captcha_store.get_code(&id) {
            let img = generate_captcha_image(&code);
            let base64 = format!("data:image/png;base64,{}", img);
            (id, base64)
        } else {
            state.captcha_store.generate()
        }
    } else {
        state.captcha_store.generate()
    };
    
    Ok(axum::response::Json(serde_json::json!({
        "captchaId": new_id,
        "captcha": image
    })))
}

#[derive(Deserialize)]
pub struct CaptchaQuery {
    pub id: String,
}

#[derive(Serialize)]
pub struct CaptchaImageResponse {
    pub captcha: String,
}

#[derive(Serialize)]
pub struct Platform {
    id: String,
    name: String,
}

pub async fn get_platform(
    State(state): State<AppState>,
) -> Result<Json<Vec<Platform>>, AppError> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT DISTINCT platform_id, platform_id FROM guild WHERE platform_id IS NOT NULL"
    )
    .fetch_all(&*state.db)
    .await?;

    let platforms: Vec<Platform> = rows.into_iter().map(|row| {
        Platform {
            id: row.0,
            name: row.1,
        }
    }).collect();

    if platforms.is_empty() {
        Ok(Json(vec![Platform { id: "discord".to_string(), name: "Discord".to_string() }]))
    } else {
        Ok(Json(platforms))
    }
}

#[derive(Serialize)]
pub struct GuildItem {
    pub id: String,
    pub name: String,
    pub platform_id: String,
    #[serde(rename = "channelId")]
    pub channel_id: Option<String>,
    pub icon: Option<String>,
    pub member_count: i32,
}

#[derive(Deserialize)]
pub struct GuildQuery {
    #[serde(rename = "platformId")]
    pub platform_id: String,
    pub key: Option<String>,
}

pub async fn get_guild(
    State(state): State<AppState>,
    Query(query): Query<GuildQuery>,
) -> Result<Json<Vec<GuildItem>>, AppError> {
    let rows = sqlx::query_as::<_, (Uuid, String, String, Option<String>, i32)>(
        "SELECT id, name, platform_id, icon, COALESCE(member_count, 0) FROM guild WHERE platform_id = $1"
    )
    .bind(&query.platform_id)
    .fetch_all(&*state.db)
    .await?;

    let guilds: Vec<GuildItem> = rows.into_iter().map(|row| {
        GuildItem {
            id: row.0.to_string(),
            name: row.1,
            platform_id: row.2,
            channel_id: None,
            icon: row.3,
            member_count: row.4,
        }
    }).collect();

    Ok(Json(guilds))
}

#[utoipa::path(
    get,
    path = "/api/v1/guild/login/captcha",
    tag = "auth",
    responses(
        (status = 200, body = CaptchaResponse)
    )
)]
pub async fn get_captcha_code(
    State(state): State<AppState>,
) -> impl IntoResponse {
    let (id, code) = state.captcha_store.generate_with_code();
    
    (StatusCode::OK, Json(CaptchaCodeResponse {
        code,
        code_id: id,
    }))
}

#[allow(dead_code)]
pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let guild_id = Uuid::parse_str(&payload.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild_id format"))?;

    let account = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, password, nickname FROM account WHERE guild_id = $1 AND username = $2 AND status = 'NORMAL'"
    )
    .bind(&guild_id)
    .bind(&payload.username)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::unauthorized("Invalid credentials"))?;

    let password_valid = bcrypt::verify(&payload.password, &account.1)
        .map_err(|e| AppError::internal(format!("Password verification failed: {}", e)))?;

    if !password_valid {
        return Err(AppError::unauthorized("Invalid credentials"));
    }

    if !state.captcha_store.verify(&payload.captcha_id, &payload.captcha) {
        return Err(AppError::unauthorized("Invalid captcha"));
    }

    let role_opt: Option<String> = sqlx::query_as::<_, (String,)>(
        "SELECT gr.name FROM guild_roles gr 
         JOIN account a ON a.custom_role_id = gr.id 
         WHERE gr.guild_id = $1 AND a.id = $2"
    )
    .bind(&guild_id)
    .bind(&account.0)
    .fetch_optional(&*state.db)
    .await?
    .map(|(r,)| r);

    let token = gam_shared::jwt::create_token(
        account.0.to_string(),
        guild_id.to_string(),
        role_opt.clone(),
        vec![],
    ).map_err(|e| gam_shared::error::AppError::internal(format!("Failed to create token: {}", e)))?;

    let current_authority = role_opt.unwrap_or_else(|| "user".to_string());

    Ok(axum::Json(LoginResponse {
        data: LoginData {
            access_token: token,
        },
        status: "ok".to_string(),
        current_authority,
    }))
}

pub fn parse_login_response(body: &str) -> Result<LoginResponse, serde_json::Error> {
    serde_json::from_str(body)
}

pub fn parse_error_response(body: &str) -> Result<ErrorResponse, serde_json::Error> {
    serde_json::from_str(body)
}