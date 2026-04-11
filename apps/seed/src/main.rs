//! Database seed script for GAM Rust
//!
//! Run with: cargo run --bin seed

use std::env;
use chrono::{Duration, Utc};
use uuid::Uuid;
use bcrypt::hash;

fn main() {
    println!("🌱 Seeding GAM database...");
    
    let database_url = env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgresql://postgres:postgres@localhost:5432/gam_db".to_string());
    
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        seed(&database_url).await;
    });
}

async fn seed(database_url: &str) {
    use sqlx::postgres::PgPoolOptions;
    
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect(database_url)
        .await
        .expect("Failed to connect to database");
    
    println!("✅ Connected to database");

    // Clear existing data
    sqlx::query("DELETE FROM account_wallet_log").execute(&pool).await.ok();
    sqlx::query("DELETE FROM account_wallet").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity_deal_apply").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity_deal").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity_apportion_apply").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity_apportion_member").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity_apportion_setting").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity_attach").execute(&pool).await.ok();
    sqlx::query("DELETE FROM commodity").execute(&pool).await.ok();
    sqlx::query("DELETE FROM account_temp").execute(&pool).await.ok();
    sqlx::query("DELETE FROM account").execute(&pool).await.ok();
    sqlx::query("DELETE FROM role_permission").execute(&pool).await.ok();
    sqlx::query("DELETE FROM guild_roles").execute(&pool).await.ok();
    sqlx::query("DELETE FROM guild_fund_log").execute(&pool).await.ok();
    sqlx::query("DELETE FROM guild_fund").execute(&pool).await.ok();
    sqlx::query("DELETE FROM guild_announcement").execute(&pool).await.ok();
    sqlx::query("DELETE FROM guild_apply").execute(&pool).await.ok();
    sqlx::query("DELETE FROM guild").execute(&pool).await.ok();
    sqlx::query("DELETE FROM channel").execute(&pool).await.ok();
    sqlx::query("DELETE FROM platform").execute(&pool).await.ok();
    sqlx::query("DELETE FROM trial_apply").execute(&pool).await.ok();
    sqlx::query("DELETE FROM payment_apply").execute(&pool).await.ok();
    sqlx::query("DELETE FROM backstage_announcement").execute(&pool).await.ok();
    sqlx::query("DELETE FROM backstage_operation_log").execute(&pool).await.ok();
    sqlx::query("DELETE FROM wallet_withdraw_apply").execute(&pool).await.ok();
    println!("🗑️  Cleared existing data");

    // Create platforms
    let platform_ids = seed_platforms(&pool).await;
    println!("✅ Created {} platforms", platform_ids.len());

    // Create channels
    let channel_ids = seed_channels(&pool, &platform_ids).await;
    println!("✅ Created {} channels", channel_ids.len());

    // Create guilds
    let guild_ids = seed_guilds(&pool, &channel_ids).await;
    println!("✅ Created {} guilds", guild_ids.len());

    // Create accounts
    seed_accounts(&pool, &guild_ids).await;
    println!("✅ Created accounts");

    // Create guild roles
    seed_roles(&pool, &guild_ids).await;
    println!("✅ Created guild roles");

    // Create commodities
    seed_commodities(&pool, &guild_ids).await;
    println!("✅ Created commodities");

    // Create backstage managers
    seed_backstage_managers(&pool).await;
    println!("✅ Created backstage managers");

    println!("\n🎉 Seed completed!");
    println!("\nTest Accounts:");
    println!("  Guild: Alpha Squad | Username: commander | Password: password123");
    println!("  Guild: Beta Force  | Username: officer1  | Password: password123");
    println!("\nBackstage:");
    println!("  Username: admin   | Password: admin123");
    println!("  Username: operator | Password: operator123");
}

async fn seed_platforms(pool: &sqlx::PgPool) -> Vec<(Uuid, String)> {
    let platforms = vec![
        ("Steam", "Steam gaming platform"),
        ("Epic", "Epic Games store"),
        ("PlayStation", "Sony PlayStation Network"),
    ];
    
    let mut ids = Vec::new();
    for (name, _desc) in platforms {
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO platform (name) VALUES ($1) RETURNING id"
        )
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap();
        ids.push((id, name.to_string()));
    }
    ids
}

async fn seed_channels(pool: &sqlx::PgPool, platforms: &[(Uuid, String)]) -> Vec<(Uuid, Uuid, String)> {
    let channel_names = vec![
        ("Steam", vec!["General", "Trading", "Support"]),
        ("Epic", vec!["Marketplace", "Support"]),
    ];
    
    let mut ids = Vec::new();
    for (platform_name, channels) in channel_names {
        let platform_id = platforms.iter()
            .find(|(_, n)| n == platform_name)
            .map(|(id, _)| id)
            .unwrap();
        
        for name in channels {
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO channel (platform_id, name) VALUES ($1, $2) RETURNING id"
        )
        .bind(platform_id)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap();
        ids.push((id, *platform_id, name.to_string()));
        }
    }
    ids
}

async fn seed_guilds(pool: &sqlx::PgPool, channels: &[(Uuid, Uuid, String)]) -> Vec<Uuid> {
    let guilds = vec![
        ("Alpha Squad", "TRIAL"),
        ("Beta Force", "NORMAL"),
        ("Gamma Team", "PREMIUM"),
    ];
    
    let mut ids = Vec::new();
    for (name, tier) in guilds {
        let channel = &channels[0];
        
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO guild (name, channel_id, platform_id, status, tier, expire_time) 
             VALUES ($1, $2, $3, 'NORMAL', $4, $5) RETURNING id"
        )
        .bind(name)
        .bind(&channel.0)
        .bind(&channel.1)
        .bind(tier)
        .bind(Utc::now() + Duration::days(30))
        .fetch_one(pool)
        .await
        .unwrap();
        
        // Create guild fund
        sqlx::query("INSERT INTO guild_fund (guild_id, amount, modify_time) VALUES ($1, $2, NOW())")
            .bind(&id)
            .bind(10000)
            .execute(pool)
            .await
            .ok();
        
        ids.push(id);
    }
    ids
}

async fn seed_accounts(pool: &sqlx::PgPool, guild_ids: &[Uuid]) {
    let password_hash = hash("password123", 10).unwrap();
    
    let test_accounts = vec![
        ("commander", "Commander Alpha"),
        ("officer1", "Officer One"),
        ("officer2", "Officer Two"),
        ("soldier1", "Soldier One"),
        ("soldier2", "Soldier Two"),
    ];
    
    for (username, nickname) in test_accounts {
        for guild_id in guild_ids {
            let channel_id = sqlx::query_scalar::<_, Uuid>(
                "SELECT channel_id FROM guild WHERE id = $1"
            )
            .bind(guild_id)
            .fetch_one(pool)
            .await
            .unwrap();
            
            let platform_id = sqlx::query_scalar::<_, Uuid>(
                "SELECT platform_id FROM guild WHERE id = $1"
            )
            .bind(guild_id)
            .fetch_one(pool)
            .await
            .unwrap();

            let id = sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO account (guild_id, channel_id, platform_id, username, nickname, password, email, status) 
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 'NORMAL') RETURNING id"
            )
            .bind(guild_id)
            .bind(&channel_id)
            .bind(&platform_id)
            .bind(username)
            .bind(nickname)
            .bind(&password_hash)
            .bind(format!("{}@example.com", username))
            .fetch_one(pool)
            .await
            .unwrap();
            
            sqlx::query("INSERT INTO account_wallet (account_id, amount, modify_time) VALUES ($1, $2, NOW())")
                .bind(&id)
                .bind(1000)
                .execute(pool)
                .await
                .ok();
        }
    }
}

async fn seed_roles(pool: &sqlx::PgPool, guild_ids: &[Uuid]) {
    for guild_id in guild_ids {
        // Default role
        let _ = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO guild_roles (guild_id, name, description, is_default, created_by) 
             VALUES ($1, 'Member', 'Default member role', true, (SELECT id FROM account WHERE guild_id = $1 LIMIT 1)) 
             RETURNING id"
        )
        .bind(guild_id)
        .fetch_one(pool)
        .await
        .ok();

        // Admin role
        let admin = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO guild_roles (guild_id, name, description, is_default, created_by) 
             VALUES ($1, 'Admin', 'Administrator role', false, (SELECT id FROM account WHERE guild_id = $1 LIMIT 1)) 
             RETURNING id"
        )
        .bind(guild_id)
        .fetch_one(pool)
        .await
        .unwrap();
        
        sqlx::query("INSERT INTO role_permission (role_id, permission) VALUES ($1, 'read')")
            .bind(&admin)
            .execute(pool)
            .await
            .ok();
        sqlx::query("INSERT INTO role_permission (role_id, permission) VALUES ($1, 'write')")
            .bind(&admin)
            .execute(pool)
            .await
            .ok();
    }
}

async fn seed_commodities(pool: &sqlx::PgPool, guild_ids: &[Uuid]) {
    let items = vec![
        ("Steel Sword", "High quality steel sword", 100),
        ("Magic Wand", "Enchanted magic wand", 250),
        ("Health Potion", "Restores 50 HP", 25),
        ("Shield", "Bronze shield", 75),
        ("Armor Set", "Full plate armor", 500),
    ];
    
    for (title, content, price) in items {
        for guild_id in guild_ids {
            let creator = sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM account WHERE guild_id = $1 LIMIT 1"
            )
            .bind(guild_id)
            .fetch_one(pool)
            .await
            .unwrap();
            
            let channel_id = sqlx::query_scalar::<_, Uuid>(
                "SELECT channel_id FROM guild WHERE id = $1"
            )
            .bind(guild_id)
            .fetch_one(pool)
            .await
            .unwrap();
            
            let platform_id = sqlx::query_scalar::<_, Uuid>(
                "SELECT platform_id FROM guild WHERE id = $1"
            )
            .bind(guild_id)
            .fetch_one(pool)
            .await
            .unwrap();

            sqlx::query(
                "INSERT INTO commodity (title, content, guild_id, platform_id, channel_id, create_user, basic_price, quantity, status, expire_time) 
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 5, 'ACTIVE', $8)"
            )
            .bind(title)
            .bind(content)
            .bind(guild_id)
            .bind(&platform_id)
            .bind(&channel_id)
            .bind(&creator)
            .bind(price)
            .bind(Utc::now() + Duration::days(30))
            .execute(pool)
            .await
            .ok();
        }
    }
}

async fn seed_backstage_managers(pool: &sqlx::PgPool) {
    let admins = vec![
        ("admin", "admin123", "ROOT"),
        ("operator", "operator123", "OPERATOR"),
        ("support", "support123", "CUSTOMER"),
    ];
    
    for (name, password, role) in admins {
        let hash = hash(password, 10).unwrap();
        
        sqlx::query(
            "INSERT INTO backstage_manager (name, password, role, status, external_id) VALUES ($1, $2, $3, 'NORMAL', gen_random_uuid())"
        )
        .bind(name)
        .bind(&hash)
        .bind(role)
        .execute(pool)
        .await
        .ok();
    }
}