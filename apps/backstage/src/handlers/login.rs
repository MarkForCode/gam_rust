use axum::{
    extract::State,
    extract::Query,
    response::{Json, IntoResponse},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use std::sync::Mutex;
use std::collections::HashMap;
use rand::Rng;

use crate::AppState;
use gam_shared::error::AppError;

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    pub captcha: String,
    pub captcha_id: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub data: LoginData,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct LoginData {
    #[serde(rename = "access_token")]
    pub access_token: String,
}

pub struct CaptchaStore {
    codes: Mutex<HashMap<String, String>>,
}

impl CaptchaStore {
    pub fn new() -> Self {
        Self {
            codes: Mutex::new(HashMap::new()),
        }
    }

    pub fn generate(&self) -> (String, String) {
        let mut rng = rand::thread_rng();
        let code: String = (0..4)
            .map(|_| (rng.gen_range(0..10) + b'0') as char)
            .collect();
        
        let id = Uuid::new_v4().to_string();
        
        self.codes.lock().unwrap().insert(id.clone(), code.clone());
        
        let image = generate_captcha_image(&code);
        
        (id, format!("data:image/png;base64,{}", image))
    }

    pub fn generate_with_code(&self) -> (String, String) {
        let mut rng = rand::thread_rng();
        let code: String = (0..4)
            .map(|_| (rng.gen_range(0..10) + b'0') as char)
            .collect();
        
        let id = Uuid::new_v4().to_string();
        
        self.codes.lock().unwrap().insert(id.clone(), code.clone());
        
        (id, code)
    }

    pub fn verify(&self, id: &str, code: &str) -> bool {
        let codes = self.codes.lock().unwrap();
        if let Some(stored) = codes.get(id) {
            stored.eq_ignore_ascii_case(code)
        } else {
            false
        }
    }

    pub fn get_code(&self, id: &str) -> Option<String> {
        let codes = self.codes.lock().unwrap();
        codes.get(id).cloned()
    }
}

fn generate_captcha_image(code: &str) -> String {
    use base64::Engine as _;
    
    let width = 120u32;
    let height = 40u32;
    
    let mut img = vec![255u8; (width * height * 3) as usize];
    
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 3) as usize;
            img[idx] = 240;
            img[idx + 1] = 240;
            img[idx + 2] = 245;
        }
    }
    
    let char_width = width / 4;
    for (i, _ch) in code.chars().enumerate() {
        let start_x = (i as u32) * char_width + 10;
        
        for dy in 0..20u32 {
            for dx in 0..15u32 {
                if dy >= height || start_x + dx >= width {
                    continue;
                }
                if (dy as f32).sin() * 10.0 > (dy as f32) {
                    continue;
                }
                let pixel_idx = ((dy * width + start_x + dx) * 3) as usize;
                if pixel_idx + 2 < img.len() {
                    img[pixel_idx] = 50;
                    img[pixel_idx + 1] = 50;
                    img[pixel_idx + 2] = 50;
                }
            }
        }
    }
    
    let mut png_data = Vec::new();
    {
        use std::io::Write;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(&mut png_data), width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&img).unwrap();
    }
    
    base64::engine::general_purpose::STANDARD.encode(&png_data)
}

#[derive(Serialize)]
struct CaptchaResponse {
    #[serde(rename = "captchaId")]
    captcha_id: String,
    captcha: String,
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

#[derive(Serialize)]
struct CaptchaCodeResponse {
    code: String,
    #[serde(rename = "codeId")]
    code_id: String,
}

pub async fn get_captcha_code(
    State(state): State<AppState>,
) -> impl IntoResponse {
    let (id, code) = state.captcha_store.generate_with_code();
    
    (StatusCode::OK, Json(CaptchaCodeResponse {
        code,
        code_id: id,
    }))
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let manager = sqlx::query_as::<_, (Uuid, String, String, String)>(
        "SELECT id, name, password, role FROM backstage_manager WHERE name = $1 AND status = 'NORMAL'"
    )
    .bind(&payload.username)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::unauthorized("Invalid credentials"))?;

    let password_valid = bcrypt::verify(&payload.password, &manager.2)
        .map_err(|e| AppError::internal(format!("Password verification failed: {}", e)))?;

    if !password_valid {
        return Err(AppError::unauthorized("Invalid credentials"));
    }

    // Verify captcha
    if !state.captcha_store.verify(&payload.captcha_id, &payload.captcha) {
        return Err(AppError::unauthorized("Invalid captcha"));
    }

    let permissions = match manager.3.as_str() {
        "ROOT" => vec!["*".to_string()],
        "OPERATOR" => vec!["read".to_string(), "write".to_string()],
        _ => vec!["read".to_string()],
    };

    let token = gam_shared::jwt::create_token(
        manager.0.to_string(),
        String::new(),
        Some(manager.3),
        permissions,
        Some(manager.0.to_string()),
        Some(manager.1.clone()),
        Some(manager.2.clone()),
        None,
        None,
        None,
        None,
        None,
        Some(false),
    ).map_err(|e| AppError::internal(format!("Failed to create token: {}", e)))?;

    sqlx::query("UPDATE backstage_manager SET last_login_time = NOW() WHERE id = $1")
        .bind(&manager.0)
        .execute(&*state.db)
        .await?;

    Ok(Json(LoginResponse {
        data: LoginData { access_token: token },
        status: "ok".to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_login_request_deserialization() {
        let json = r#"{
            "username": "admin",
            "password": "password123",
            "captcha": "abc",
            "captcha_id": "xyz"
        }"#;
        let request: LoginRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.username, "admin");
        assert_eq!(request.password, "password123");
    }

    #[test]
    fn test_login_response_serialization() {
        let response = LoginResponse {
            data: LoginData { access_token: "token123".to_string() },
            status: "ok".to_string(),
        };
        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("token123"));
        assert!(json.contains("ok"));
    }

    #[test]
    fn test_login_data_serialization() {
        let data = LoginData { access_token: "jwt_token_here".to_string() };
        let json = serde_json::to_string(&data).unwrap();
        assert!(json.contains("access_token"));
        assert!(json.contains("jwt_token_here"));
    }
}