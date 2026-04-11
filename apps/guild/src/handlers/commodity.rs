use axum::{
    extract::{Path, Query, State, Extension},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct QueryParams {
    pub title: Option<String>,
    pub r#type: Option<String>,
    pub status: Option<String>,
    pub cursor: Option<String>,
    pub current: Option<i32>,
    #[serde(rename = "pageSize")]
    pub page_size: Option<i32>,
    #[serde(rename = "publicLevel")]
    pub public_level: Option<String>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct CreateCommodityDto {
    pub title: String,
    pub r#type: String,
    pub content: String,
    #[serde(rename = "basicPrice")]
    pub basic_price: i32,
    pub quantity: Option<i32>,
    #[serde(rename = "publicLevel")]
    pub public_level: Option<String>,
    pub file: Option<String>,
    pub apportions: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct UpdateCommodityDto {
    pub title: Option<String>,
    pub content: Option<String>,
    #[serde(rename = "basicPrice")]
    pub basic_price: Option<i32>,
    pub quantity: Option<i32>,
    #[serde(rename = "publicLevel")]
    pub public_level: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CommodityListItem {
    pub id: String,
    pub title: String,
    pub r#type: String,
    pub content: String,
    #[serde(rename = "basicPrice")]
    pub basic_price: i32,
    pub quantity: i32,
    #[serde(rename = "sellQuantity")]
    pub sell_quantity: i32,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    pub creator: Option<Creator>,
    #[serde(rename = "commodityAttach")]
    pub commodity_attach: Option<Vec<Attach>>,
}

#[derive(Debug, Serialize)]
pub struct Creator {
    pub avatar: Option<String>,
    pub nickname: String,
    pub username: String,
}

#[derive(Debug, Serialize)]
pub struct Attach {
    #[serde(rename = "objectId")]
    pub object_id: String,
    #[serde(rename = "type")]
    pub r#type: String,
}

#[derive(Debug, Serialize)]
pub struct CommodityDetail {
    pub id: String,
    pub title: String,
    pub r#type: String,
    pub content: String,
    #[serde(rename = "basicPrice")]
    pub basic_price: i32,
    pub quantity: i32,
    #[serde(rename = "sellQuantity")]
    pub sell_quantity: i32,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    pub creator: Creator,
    #[serde(rename = "commodityAttach")]
    pub commodity_attach: Vec<Attach>,
    #[serde(rename = "commodityApportion")]
    pub commodity_apportion: Vec<ApportionMember>,
}

#[derive(Debug, Serialize)]
pub struct ApportionMember {
    pub account: ApportionAccount,
    pub proportion: i32,
}

#[derive(Debug, Serialize)]
pub struct ApportionAccount {
    pub id: String,
    pub username: String,
    pub nickname: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<QueryParams>,
) -> Result<Json<Vec<CommodityListItem>>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let mut query = sqlx::query_as::<_, (String, String, String, String, i32, i32, i32, String, DateTime<Utc>, String, String, String, Option<String>)>(
        "SELECT c.id, c.title, c.type, c.content, c.basic_price, c.quantity, c.sell_quantity, c.status, c.create_time, 
                a.nickname, a.username, a.avatar, ca.object_id
         FROM commodity c
         JOIN account a ON c.create_user = a.id
         LEFT JOIN commodity_attach ca ON c.id = ca.commodity_id
         WHERE c.guild_id = $1 AND c.expireime >= NOW() AND c.status != 'DELETED'
           AND c.public_level = 'GUILD'
           AND ($2::text IS NULL OR c.title LIKE '%' || $2::text || '%')
           AND ($3::text IS NULL OR c.type = $3::text)
           AND ($4::text IS NULL OR c.status = $4::text)
         ORDER BY c.create_time DESC
         LIMIT 9"
    )
    .bind(&guild_id)
    .bind(&params.title)
    .bind(&params.r#type)
    .bind(&params.status);

    let rows = query.fetch_all(&*state.db).await?;

    let mut commodities: Vec<CommodityListItem> = Vec::new();
    let mut commodity_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for row in rows {
        let id = row.0.clone();
        let idx = if let Some(i) = commodity_map.get(&id) {
            *i
        } else {
            let idx = commodities.len();
            commodity_map.insert(id.clone(), idx);
            commodities.push(CommodityListItem {
                id: row.0,
                title: row.1,
                r#type: row.2,
                content: row.3,
                basic_price: row.4,
                quantity: row.5,
                sell_quantity: row.6,
                status: row.7,
                create_time: row.8.to_rfc3339(),
                creator: Some(Creator {
                    avatar: Some(row.11),
                    nickname: row.9,
                    username: row.10,
                }),
                commodity_attach: None,
            });
            idx
        };

        if let Some(object_id) = row.12 {
            if let Some(ref mut attaches) = commodities[idx].commodity_attach {
                attaches.push(Attach {
                    object_id,
                    r#type: "IMAGE".to_string(),
                });
            } else {
                commodities[idx].commodity_attach = Some(vec![Attach {
                    object_id,
                    r#type: "IMAGE".to_string(),
                }]);
            }
        }
    }

    Ok(Json(commodities))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateCommodityDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;
    let account_id = Uuid::parse_str(&claims.sub)
        .map_err(|_| AppError::bad_request("Invalid account ID"))?;

    let account = sqlx::query_as::<_, (Uuid, Uuid, Uuid)>(
        "SELECT id, guild_id, platform_id, channel_id FROM account WHERE id = $1"
    )
    .bind(&account_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Account not found"))?;

    let channel = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT id, platform_id FROM channel WHERE guild_id = $1 LIMIT 1"
    )
    .bind(&guild_id)
    .fetch_optional(&*state.db)
    .await?;

    let (channel_id, platform_id) = match channel {
        Some(c) => (c.0, c.1),
        None => return Err(AppError::not_found("Channel not found")),
    };

    let expire_time = Utc::now() + chrono::Duration::days(30);

    let commodity = sqlx::query_as::<_, (Uuid,)>(
        "INSERT INTO commodity (title, type, content, guild_id, platform_id, channel_id, create_user, basic_price, quantity, public_level, status, expireime)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'ACTIVE', $11)
         RETURNING id"
    )
    .bind(&payload.title)
    .bind(&payload.r#type)
    .bind(&payload.content)
    .bind(&guild_id)
    .bind(&platform_id)
    .bind(&channel_id)
    .bind(&account_id)
    .bind(&payload.basic_price)
    .bind(&payload.quantity.unwrap_or(1))
    .bind(&payload.public_level.unwrap_or_else(|| "GUILD".to_string()))
    .bind(&expire_time)
    .fetch_one(&*state.db)
    .await?;

    if let Some(file) = &payload.file {
        sqlx::query(
            "INSERT INTO commodity_attach (commodity_id, type, object_id) VALUES ($1, 'IMAGE', $2)"
        )
        .bind(&commodity.0)
        .bind(file)
        .execute(&*state.db)
        .await?;
    }

    if let Some(apportions) = &payload.apportions {
        let mut tx = state.db.begin().await?;
        
        sqlx::query(
            "INSERT INTO commodity_apportion_member (commodity_id, account_id, proportion) VALUES ($1, $2, 2)"
        )
        .bind(&commodity.0)
        .bind(&account_id)
        .execute(&mut *tx)
        .await?;

        for apportion_id in apportions {
            sqlx::query(
                "INSERT INTO commodity_apportion_member (commodity_id, account_id, proportion) VALUES ($1, $2, 1)"
            )
            .bind(&commodity.0)
            .bind(apportion_id)
            .execute(&mut *tx)
            .await?;
        }
        
        tx.commit().await?;
    }

    Ok(Json(serde_json::json!({ "id": commodity.0, "success": true })))
}

pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<CommodityDetail>, AppError> {
    let commodity = sqlx::query_as::<_, (String, String, String, String, i32, i32, i32, String, DateTime<Utc>, String, String, String)>(
        "SELECT c.id, c.title, c.type, c.content, c.basic_price, c.quantity, c.sell_quantity, c.status, c.create_time,
                a.nickname, a.username, a.avatar
         FROM commodity c
         JOIN account a ON c.create_user = a.id
         WHERE c.id = $1"
    )
    .bind(&id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Commodity not found"))?;

    let attaches = sqlx::query_as::<_, (String, String)>(
        "SELECT object_id, type FROM commodity_attach WHERE commodity_id = $1"
    )
    .bind(&id)
    .fetch_all(&*state.db)
    .await?;

    let apportion_members = sqlx::query_as::<_, (String, String, String, i32)>(
        "SELECT am.account_id, a.username, a.nickname, am.proportion
         FROM commodity_apportion_member am
         JOIN account a ON am.account_id = a.id
         WHERE am.commodity_id = $1"
    )
    .bind(&id)
    .fetch_all(&*state.db)
    .await?;

    Ok(Json(CommodityDetail {
        id: commodity.0,
        title: commodity.1,
        r#type: commodity.2,
        content: commodity.3,
        basic_price: commodity.4,
        quantity: commodity.5,
        sell_quantity: commodity.6,
        status: commodity.7,
        create_time: commodity.8.to_rfc3339(),
        creator: Creator {
            avatar: Some(commodity.11),
            nickname: commodity.9,
            username: commodity.10,
        },
        commodity_attach: attaches.iter().map(|a| Attach {
            object_id: a.0.clone(),
            r#type: a.1.clone(),
        }).collect(),
        commodity_apportion: apportion_members.iter().map(|am| ApportionMember {
            account: ApportionAccount {
                id: am.0.clone(),
                username: am.1.clone(),
                nickname: am.2.clone(),
            },
            proportion: am.3,
        }).collect(),
    }))
}

pub async fn update(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateCommodityDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let commodity = sqlx::query_as::<_, (String, String)>(
        "SELECT id, create_user FROM commodity WHERE id = $1 AND status != 'DELETED'"
    )
    .bind(&id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Commodity not found"))?;

    if commodity.1 != claims.sub {
        return Err(AppError::forbidden("Only the creator can edit"));
    }

    let mut updates = Vec::new();
    let mut param_idx = 1;

    if let Some(title) = &payload.title {
        updates.push(format!("title = ${}", param_idx));
        param_idx += 1;
    }
    if let Some(content) = &payload.content {
        updates.push(format!("content = ${}", param_idx));
        param_idx += 1;
    }
    if let Some(basic_price) = &payload.basic_price {
        updates.push(format!("basic_price = ${}", param_idx));
        param_idx += 1;
    }
    if let Some(quantity) = &payload.quantity {
        updates.push(format!("quantity = ${}", param_idx));
        param_idx += 1;
    }
    if let Some(public_level) = &payload.public_level {
        updates.push(format!("public_level = ${}", param_idx));
        param_idx += 1;
    }
    if let Some(status) = &payload.status {
        updates.push(format!("status = ${}", param_idx));
        param_idx += 1;
    }

    updates.push(format!("modify_time = NOW()"));
    updates.push(format!("modify_user = ${}", param_idx));
    param_idx += 1;

    let mut query_str = format!("UPDATE commodity SET {} WHERE id = ${}", updates.join(", "), param_idx);
    
    let mut query = sqlx::query(&query_str);
    
    param_idx = 1;
    if let Some(title) = &payload.title { query = query.bind(title); param_idx += 1; }
    if let Some(content) = &payload.content { query = query.bind(content); param_idx += 1; }
    if let Some(basic_price) = &payload.basic_price { query = query.bind(basic_price); param_idx += 1; }
    if let Some(quantity) = &payload.quantity { query = query.bind(quantity); param_idx += 1; }
    if let Some(public_level) = &payload.public_level { query = query.bind(public_level); param_idx += 1; }
    if let Some(status) = &payload.status { query = query.bind(status); param_idx += 1; }
    query = query.bind(&claims.sub);
    query = query.bind(&id);
    
    query.execute(&*state.db).await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let commodity = sqlx::query_as::<_, (String, i32, i32)>(
        "SELECT id, 
                (SELECT COUNT(*) FROM commodity_deal WHERE commodity_id = $1 AND status != 'COMPLETED' AND status != 'CANCELLED') as deal_count,
                (SELECT COUNT(*) FROM commodity_deal_apply WHERE commodity_id = $1 AND status = 'PENDING') as apply_count
         FROM commodity WHERE id = $1"
    )
    .bind(&id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Commodity not found"))?;

    let deals: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM commodity_deal WHERE commodity_id = $1 AND status NOT IN ('COMPLETED', 'CANCELLED')"
    )
    .bind(&id)
    .fetch_one(&*state.db)
    .await?;

    let applies: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM commodity_deal_apply WHERE commodity_id = $1 AND status = 'PENDING'"
    )
    .bind(&id)
    .fetch_one(&*state.db)
    .await?;

    if deals.0 > 0 || applies.0 > 0 {
        return Err(AppError::forbidden("Commodity has ongoing deals"));
    }

    sqlx::query(
        "UPDATE commodity SET status = 'DELETED', modify_time = NOW(), modify_user = $1 WHERE id = $2"
    )
    .bind(&claims.sub)
    .bind(&id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn manage_list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Result<Json<Vec<serde_json::Value>>, AppError> {
    let commodities = sqlx::query_as::<_, (String, String, String, i32, i32, i32, String, DateTime<Utc>, String, String)>(
        "SELECT c.id, c.title, c.type, c.basic_price, c.quantity, c.sell_quantity, c.status, c.create_time,
                a.username, a.nickname
         FROM commodity c
         JOIN account a ON c.create_user = a.id
         WHERE c.guild_id = $1 AND c.create_user = $2 AND c.status != 'DELETED'
         ORDER BY c.create_time DESC"
    )
    .bind(&claims.guild_id)
    .bind(&claims.sub)
    .fetch_all(&*state.db)
    .await?;

    let result: Vec<serde_json::Value> = commodities.iter().map(|c| {
        serde_json::json!({
            "id": c.0,
            "title": c.1,
            "type": c.2,
            "basicPrice": c.3,
            "quantity": c.4,
            "sellQuantity": c.5,
            "status": c.6,
            "createTime": c.7.to_rfc3339(),
            "creator": {
                "id": "",
                "username": c.8,
                "nickname": c.9,
            }
        })
    }).collect();

    Ok(Json(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_params_defaults() {
        let params = QueryParams {
            title: None,
            r#type: None,
            status: None,
            cursor: None,
            current: None,
            page_size: None,
            public_level: None,
        };
        
        assert!(params.title.is_none());
        assert!(params.status.is_none());
        assert_eq!(params.page_size, None);
    }

    #[test]
    fn test_query_params_with_values() {
        let json = r#"{
            "title": " sword",
            "type": "WEAPON",
            "status": "ACTIVE",
            "pageSize": 20
        }"#;
        
        let params: QueryParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.title, Some(" sword".to_string()));
        assert_eq!(params.r#type, Some("WEAPON".to_string()));
        assert_eq!(params.status, Some("ACTIVE".to_string()));
        assert_eq!(params.page_size, Some(20));
    }

    #[test]
    fn test_create_commodity_dto_serialization() {
        let dto = CreateCommodityDto {
            title: "Steel Sword".to_string(),
            r#type: "WEAPON".to_string(),
            content: "A sharp steel sword".to_string(),
            basic_price: 100,
            quantity: Some(5),
            public_level: Some("GUILD".to_string()),
            file: None,
            apportions: None,
        };
        
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains("Steel Sword"));
        assert!(json.contains("WEAPON"));
        assert!(json.contains("100"));
    }

    #[test]
    fn test_create_commodity_dto_deserialization() {
        let json = r#"{
            "title": "Magic Wand",
            "type": "MAGIC",
            "content": "Enchanted wand",
            "basicPrice": 250,
            "quantity": 3,
            "publicLevel": "PUBLIC"
        }"#;
        
        let dto: CreateCommodityDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.title, "Magic Wand");
        assert_eq!(dto.r#type, "MAGIC");
        assert_eq!(dto.basic_price, 250);
        assert_eq!(dto.quantity, Some(3));
    }

    #[test]
    fn test_update_commodity_dto_partial_update() {
        let json = r#"{
            "title": "Updated Title",
            "basicPrice": 150
        }"#;
        
        let dto: UpdateCommodityDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.title, Some("Updated Title".to_string()));
        assert_eq!(dto.basic_price, Some(150));
        assert!(dto.content.is_none());
    }

    #[test]
    fn test_commodity_list_item_serialization() {
        let item = CommodityListItem {
            id: "uuid-123".to_string(),
            title: "Shield".to_string(),
            r#type: "ARMOR".to_string(),
            content: "Bronze shield".to_string(),
            basic_price: 75,
            quantity: 10,
            sell_quantity: 5,
            status: "ACTIVE".to_string(),
            create_time: "2024-01-01T00:00:00Z".to_string(),
            creator: Some(Creator {
                avatar: Some("avatar.png".to_string()),
                nickname: "Admin".to_string(),
                username: "admin".to_string(),
            }),
            commodity_attach: None,
        };
        
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("Shield"));
        assert!(json.contains("basicPrice"));
        assert!(json.contains("sellQuantity"));
    }

    #[test]
    fn test_commodity_detail_serialization() {
        let detail = CommodityDetail {
            id: "uuid-456".to_string(),
            title: "Potion".to_string(),
            r#type: "CONSUMABLE".to_string(),
            content: "Health potion".to_string(),
            basic_price: 25,
            quantity: 100,
            sell_quantity: 50,
            status: "ACTIVE".to_string(),
            create_time: "2024-01-01T00:00:00Z".to_string(),
            creator: Creator {
                avatar: None,
                nickname: "Seller".to_string(),
                username: "seller".to_string(),
            },
            commodity_attach: vec![
                Attach {
                    object_id: "img1.png".to_string(),
                    r#type: "IMAGE".to_string(),
                },
            ],
            commodity_apportion: vec![
                ApportionMember {
                    account: ApportionAccount {
                        id: "acc-1".to_string(),
                        username: "user1".to_string(),
                        nickname: "User One".to_string(),
                    },
                    proportion: 2,
                },
            ],
        };
        
        let json = serde_json::to_string(&detail).unwrap();
        assert!(json.contains("Potion"));
        assert!(json.contains("commodityApportion"));
        assert!(json.contains("commodityAttach"));
    }

    #[test]
    fn test_creator_defaults() {
        let creator = Creator {
            avatar: None,
            nickname: "TestUser".to_string(),
            username: "testuser".to_string(),
        };
        
        assert!(creator.avatar.is_none());
        assert_eq!(creator.nickname, "TestUser");
    }

    #[test]
    fn test_attach_struct() {
        let attach = Attach {
            object_id: "file123.jpg".to_string(),
            r#type: "IMAGE".to_string(),
        };
        
        assert_eq!(attach.object_id, "file123.jpg");
        assert_eq!(attach.r#type, "IMAGE");
    }
}