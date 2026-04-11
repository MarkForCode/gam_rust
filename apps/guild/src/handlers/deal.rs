use axum::{
    extract::{Query, State, Extension},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

use crate::AppState;
use gam_shared::{error::AppError, jwt::Claims};

#[derive(Debug, Deserialize)]
pub struct DealApplyRequest {
    #[serde(rename = "commodityId")]
    pub commodity_id: String,
    pub bid: i32,
    pub quantity: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct ApproveDealRequest {
    #[serde(rename = "commodityId")]
    pub commodity_id: String,
    #[serde(rename = "buyerId")]
    pub buyer_id: String,
    pub quantity: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct ConfirmDealRequest {
    pub id: String,
    pub tax: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct QueryDealParams {
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DealListItem {
    pub id: String,
    #[serde(rename = "commodityId")]
    pub commodity_id: String,
    pub title: String,
    pub bid: i32,
    pub quantity: i32,
    pub status: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    pub buyer: Option<BuyerInfo>,
    pub seller: Option<SellerInfo>,
}

#[derive(Debug, Serialize)]
pub struct BuyerInfo {
    pub id: String,
    pub username: String,
    pub nickname: String,
}

#[derive(Debug, Serialize)]
pub struct SellerInfo {
    pub id: String,
    pub username: String,
    pub nickname: String,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<QueryDealParams>,
) -> Result<Json<Vec<DealListItem>>, AppError> {
    let guild_id = Uuid::parse_str(&claims.guild_id)
        .map_err(|_| AppError::bad_request("Invalid guild ID"))?;

    let status_filter = match params.status.as_deref() {
        Some("PENDING") => "PENDING",
        Some("CONFIRMING") => "CONFIRMING", 
        Some("COMPLETED") => "COMPLETED",
        Some("CANCELLED") => "CANCELLED",
        _ => "",
    };

    let query_str = if status_filter.is_empty() {
        "SELECT d.id, d.commodity_id, c.title, d.bid, d.quantity, d.status, d.create_time,
                b.id as buyer_id, b.username as buyer_username, b.nickname as buyer_nickname,
                a.id as seller_id, a.username as seller_username, a.nickname as seller_nickname
         FROM commodity_deal d
         JOIN commodity c ON d.commodity_id = c.id
         JOIN account b ON d.buyer_id = b.id
         JOIN account a ON c.create_user = a.id
         WHERE c.guild_id = $1
         ORDER BY d.create_time DESC
         LIMIT 50".to_string()
    } else {
        format!("SELECT d.id, d.commodity_id, c.title, d.bid, d.quantity, d.status, d.create_time,
                b.id as buyer_id, b.username as buyer_username, b.nickname as buyer_nickname,
                a.id as seller_id, a.username as seller_username, a.nickname as seller_nickname
         FROM commodity_deal d
         JOIN commodity c ON d.commodity_id = c.id
         JOIN account b ON d.buyer_id = b.id
         JOIN account a ON c.create_user = a.id
         WHERE c.guild_id = $1 AND d.status = $2
         ORDER BY d.create_time DESC
         LIMIT 50")
    };

    let rows = if status_filter.is_empty() {
        sqlx::query_as::<_, (String, String, String, i32, i32, String, DateTime<Utc>, String, String, String, String, String, String)>(
            &query_str
        )
        .bind(&guild_id)
        .fetch_all(&*state.db)
        .await?
    } else {
        sqlx::query_as::<_, (String, String, String, i32, i32, String, DateTime<Utc>, String, String, String, String, String, String)>(
            &query_str
        )
        .bind(&guild_id)
        .bind(status_filter)
        .fetch_all(&*state.db)
        .await?
    };

    let deals: Vec<DealListItem> = rows.iter().map(|r| {
        DealListItem {
            id: r.0.clone(),
            commodity_id: r.1.clone(),
            title: r.2.clone(),
            bid: r.3,
            quantity: r.4,
            status: r.5.clone(),
            create_time: r.6.to_rfc3339(),
            buyer: Some(BuyerInfo {
                id: r.7.clone(),
                username: r.8.clone(),
                nickname: r.9.clone(),
            }),
            seller: Some(SellerInfo {
                id: r.10.clone(),
                username: r.11.clone(),
                nickname: r.12.clone(),
            }),
        }
    }).collect();

    Ok(Json(deals))
}

pub async fn apply(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<DealApplyRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let commodity = sqlx::query_as::<_, (String, i32, i32, String, i32)>(
        "SELECT id, quantity, sell_quantity, status, basic_price FROM commodity WHERE id = $1"
    )
    .bind(&payload.commodity_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Commodity not found"))?;

    if commodity.3 != "ACTIVE" {
        return Err(AppError::forbidden("Commodity is not available"));
    }

    let remaining = commodity.1 - commodity.2;
    let qty = payload.quantity.unwrap_or(1);
    if remaining < qty {
        return Err(AppError::bad_request(&format!("Insufficient stock, max: {}", remaining)));
    }

    let existing_apply: Option<(String,)> = sqlx::query_as(
        "SELECT status FROM commodity_deal_apply WHERE commodity_id = $1 AND buyer_id = $2"
    )
    .bind(&payload.commodity_id)
    .bind(&claims.sub)
    .fetch_optional(&*state.db)
    .await?;

    if let Some((status,)) = existing_apply {
        if status == "CONFIRM" {
            return Err(AppError::bad_request("Already applied for this commodity"));
        }
    }

    let existing_deal: Option<(String,)> = sqlx::query_as(
        "SELECT status FROM commodity_deal WHERE commodity_id = $1 AND buyer_id = $2"
    )
    .bind(&payload.commodity_id)
    .bind(&claims.sub)
    .fetch_optional(&*state.db)
    .await?;

    if existing_deal.is_some() {
        return Err(AppError::bad_request("Already purchased this commodity"));
    }

    sqlx::query(
        "INSERT INTO commodity_deal_apply (commodity_id, buyer_id, bid, quantity, status)
         VALUES ($1, $2, $3, $4, 'PENDING')
         ON CONFLICT (commodity_id, buyer_id) DO UPDATE SET bid = $3, quantity = $4, status = 'PENDING'"
    )
    .bind(&payload.commodity_id)
    .bind(&claims.sub)
    .bind(&payload.bid)
    .bind(&qty)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Application successful" })))
}

pub async fn approve(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<ApproveDealRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let commodity = sqlx::query_as::<_, (String, String)>(
        "SELECT id, create_user FROM commodity WHERE id = $1"
    )
    .bind(&payload.commodity_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Commodity not found"))?;

    if commodity.1 != claims.sub {
        return Err(AppError::forbidden("Only the seller can approve"));
    }

    let apply = sqlx::query_as::<_, (String, String, i32, i32)>(
        "SELECT commodity_id, buyer_id, bid, quantity FROM commodity_deal_apply 
         WHERE commodity_id = $1 AND buyer_id = $2 AND status = 'PENDING'"
    )
    .bind(&payload.commodity_id)
    .bind(&payload.buyer_id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Application not found or already processed"))?;

    sqlx::query("DELETE FROM commodity_deal_apply WHERE commodity_id = $1 AND buyer_id != $2")
        .bind(&payload.commodity_id)
        .bind(&payload.buyer_id)
        .execute(&*state.db)
        .await?;

    let qty = payload.quantity.unwrap_or(apply.3);

    sqlx::query(
        "INSERT INTO commodity_deal (commodity_id, buyer_id, bid, quantity, status)
         VALUES ($1, $2, $3, $4, 'CONFIRMING')
         ON CONFLICT (commodity_id, buyer_id) DO UPDATE SET status = 'CONFIRMING'"
    )
    .bind(&payload.commodity_id)
    .bind(&payload.buyer_id)
    .bind(&apply.2)
    .bind(&qty)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Buyer selected, transaction in progress" })))
}

pub async fn buyer_confirm(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<ConfirmDealRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let deal = sqlx::query_as::<_, (String, String, String)>(
        "SELECT id, buyer_id, status FROM commodity_deal WHERE id = $1"
    )
    .bind(&payload.id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Deal not found"))?;

    if deal.1 != claims.sub {
        return Err(AppError::forbidden("Only the buyer can confirm"));
    }

    if deal.2 != "CONFIRMING" {
        return Err(AppError::bad_request("Deal is not in confirming state"));
    }

    sqlx::query(
        "UPDATE commodity_deal SET buyer_confirm_time = NOW(), status = 'COMPLETED' WHERE id = $1"
    )
    .bind(&payload.id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn seller_confirm(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<ConfirmDealRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let deal = sqlx::query_as::<_, (String, String, String, i32, i32)>(
        "SELECT d.id, c.create_user, d.status, d.bid, d.quantity 
         FROM commodity_deal d JOIN commodity c ON d.commodity_id = c.id 
         WHERE d.id = $1"
    )
    .bind(&payload.id)
    .fetch_optional(&*state.db)
    .await?
    .ok_or_else(|| AppError::not_found("Deal not found"))?;

    if deal.1 != claims.sub {
        return Err(AppError::forbidden("Only the seller can confirm"));
    }

    if deal.2 != "COMPLETED" {
        return Err(AppError::bad_request("Buyer has not confirmed yet"));
    }

    let tax = payload.tax.unwrap_or(0);
    let total = deal.3 * deal.4;
    let seller_amount = total - tax;

    let commodity = sqlx::query_as::<_, (i32, i32)>(
        "SELECT quantity, sell_quantity FROM commodity WHERE id = (SELECT commodity_id FROM commodity_deal WHERE id = $1)"
    )
    .bind(&payload.id)
    .fetch_one(&*state.db)
    .await?;

    sqlx::query("UPDATE commodity SET sell_quantity = $1 WHERE id = (SELECT commodity_id FROM commodity_deal WHERE id = $2)")
        .bind(commodity.1 + deal.4)
        .bind(&payload.id)
        .execute(&*state.db)
        .await?;

    sqlx::query(
        "UPDATE commodity_deal SET seller_confirm_time = NOW(), seller_confirm_user = $1, tax = $2, status = 'COMPLETED' WHERE id = $3"
    )
    .bind(&claims.sub)
    .bind(&tax)
    .bind(&payload.id)
    .execute(&*state.db)
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "message": "Transaction completed, profit shared" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deal_apply_request_deserialization() {
        let json = r#"{
            "commodityId": "comm-123",
            "bid": 150,
            "quantity": 2
        }"#;
        
        let request: DealApplyRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.commodity_id, "comm-123");
        assert_eq!(request.bid, 150);
        assert_eq!(request.quantity, Some(2));
    }

    #[test]
    fn test_deal_apply_request_with_defaults() {
        let json = r#"{
            "commodityId": "comm-456",
            "bid": 100
        }"#;
        
        let request: DealApplyRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.commodity_id, "comm-456");
        assert_eq!(request.quantity, None);
    }

    #[test]
    fn test_approve_deal_request_deserialization() {
        let json = r#"{
            "commodityId": "comm-123",
            "buyerId": "buyer-456",
            "quantity": 3
        }"#;
        
        let request: ApproveDealRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.commodity_id, "comm-123");
        assert_eq!(request.buyer_id, "buyer-456");
    }

    #[test]
    fn test_confirm_deal_request_deserialization() {
        let json = r#"{
            "id": "deal-789",
            "tax": 10
        }"#;
        
        let request: ConfirmDealRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.id, "deal-789");
        assert_eq!(request.tax, Some(10));
    }

    #[test]
    fn test_confirm_deal_request_without_tax() {
        let json = r#"{
            "id": "deal-111"
        }"#;
        
        let request: ConfirmDealRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.id, "deal-111");
        assert_eq!(request.tax, None);
    }

    #[test]
    fn test_query_deal_params_defaults() {
        let params = QueryDealParams {
            status: None,
        };
        
        assert!(params.status.is_none());
    }

    #[test]
    fn test_query_deal_params_with_status() {
        let json = r#"{"status": "COMPLETED"}"#;
        
        let params: QueryDealParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.status, Some("COMPLETED".to_string()));
    }

    #[test]
    fn test_deal_list_item_serialization() {
        let item = DealListItem {
            id: "deal-001".to_string(),
            commodity_id: "comm-001".to_string(),
            title: "Steel Sword".to_string(),
            bid: 200,
            quantity: 1,
            status: "CONFIRMING".to_string(),
            create_time: "2024-01-15T10:30:00Z".to_string(),
            buyer: Some(BuyerInfo {
                id: "buyer-123".to_string(),
                username: "buyer1".to_string(),
                nickname: "Buyer One".to_string(),
            }),
            seller: Some(SellerInfo {
                id: "seller-456".to_string(),
                username: "seller1".to_string(),
                nickname: "Seller One".to_string(),
            }),
        };
        
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("deal-001"));
        assert!(json.contains("CONFIRMING"));
        assert!(json.contains("buyer"));
        assert!(json.contains("seller"));
    }

    #[test]
    fn test_buyer_info_defaults() {
        let buyer = BuyerInfo {
            id: "id-123".to_string(),
            username: "user".to_string(),
            nickname: "Nick".to_string(),
        };
        
        assert_eq!(buyer.id, "id-123");
        assert_eq!(buyer.username, "user");
    }

    #[test]
    fn test_seller_info_defaults() {
        let seller = SellerInfo {
            id: "id-456".to_string(),
            username: "admin".to_string(),
            nickname: "Admin".to_string(),
        };
        
        assert_eq!(seller.id, "id-456");
    }
}