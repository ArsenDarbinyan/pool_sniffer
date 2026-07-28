// listener.rs
use solana_client::{
    nonblocking::pubsub_client::PubsubClient, 
    rpc_config::RpcTransactionLogsConfig
};
use solana_sdk::{commitment_config::CommitmentConfig, pubkey::Pubkey};
use tokio::sync::mpsc;
use std::{time::Duration, collections::HashMap};
use log::{info, warn, error};
use serde_json::Value;
use std::fs::{OpenOptions, File};
use std::io::{Write, BufWriter};

/// Каналы для передачи данных между компонентами
pub struct ListenerChannels {
    pub new_transactions: mpsc::Sender<String>, // Сигнатуры новых транзакций
    pub token_mints: mpsc::Sender<String>,       // Адреса новых токенов
    pub mev_opportunities: mpsc::Sender<Value>,  // Обнаруженные MEV-возможности
}

/// Конфигурация слушателя
pub struct ListenerConfig {
    pub rpc_ws_url: String,
    pub tracked_programs: Vec<Pubkey>, // Программы для отслеживания
    pub log_file: String,
}

/// Запуск слушателя
pub async fn start_listener(config: ListenerConfig, channels: ListenerChannels) {
    // Настройка логгера
    let log_file = setup_logger(&config.log_file);
    
    info!("Starting Solana MEV Listener...");
    info!("Connecting to: {}", config.rpc_ws_url);
    
    let pubsub = match PubsubClient::new(&config.rpc_ws_url).await {
        Ok(client) => client,
        Err(e) => {
            error!("Connection failed: {:?}", e);
            return;
        }
    };

    // Подписка на логи транзакций
    let (mut logs_sub, logs_unsub) = pubsub
        .logs_subscribe(
            RpcTransactionLogsConfig {
                commitment: Some(CommitmentConfig::confirmed()),
            },
            solana_client::rpc_filter::RpcTransactionLogsFilter::Mentions(vec![]),
        )
        .await
        .expect("Failed to subscribe to logs");

    info!("Successfully connected to Solana WebSocket");
    
    // Обработка входящих сообщений
    while let Some(log) = logs_sub.next().await {
        let log_value: Value = serde_json::from_str(&log.to_string()).unwrap();
        
        // Логирование всего в консоль и файл
        log_transaction(&log_value, &log_file);
        
        // Обработка транзакции
        process_transaction(&log_value, &config, &channels).await;
    }

    logs_unsub().await;
}

/// Обработка транзакции
async fn process_transaction(
    log_value: &Value,
    config: &ListenerConfig,
    channels: &ListenerChannels,
) {
    let signature = log_value["result"]["value"]["signature"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    // Отправляем сигнатуру транзакции
    if let Err(e) = channels.new_transactions.send(signature.clone()).await {
        warn!("Failed to send transaction: {}", e);
    }

    // Анализ логов на наличие MEV-сигналов
    if let Some(logs) = log_value["result"]["value"]["logs"].as_array() {
        let mut is_mev_candidate = false;
        let mut new_mints = Vec::new();

        for log in logs {
            let log_str = log.as_str().unwrap_or("");
            
            // Обнаружение создания токена
            if log_str.contains("InitializeMint") {
                if let Some(mint) = extract_mint_address(log_str) {
                    new_mints.push(mint.clone());
                    if let Err(e) = channels.token_mints.send(mint).await {
                        warn!("Failed to send mint: {}", e);
                    }
                }
            }
            
            // Обнаружение MEV-паттернов
            if detect_mev_pattern(log_str) {
                is_mev_candidate = true;
            }
        }

        // Отправка MEV-возможности
        if is_mev_candidate {
            let mev_data = serde_json::json!({
                "signature": signature,
                "timestamp": chrono::Utc::now().to_rfc3339(),
                "mints": new_mints,
            });
            
            if let Err(e) = channels.mev_opportunities.send(mev_data).await {
                warn!("Failed to send MEV opportunity: {}", e);
            }
        }
    }
}

/// Настройка логгера
fn setup_logger(log_path: &str) -> BufWriter<File> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .expect("Failed to open log file");
    
    BufWriter::new(file)
}

/// Логирование транзакции
fn log_transaction(log_value: &Value, log_file: &mut BufWriter<File>) {
    let log_line = format!("{}\n", log_value.to_string());
    
    // Вывод в консоль
    info!("New transaction: {}", log_value["result"]["value"]["signature"]);
    
    // Запись в файл
    if let Err(e) = log_file.write_all(log_line.as_bytes()) {
        eprintln!("Failed to write to log file: {}", e);
    }
}

/// Извлечение адреса токена из лога
fn extract_mint_address(log: &str) -> Option<String> {
    // Паттерн: "Program log: InitializeMint { mint: ADDRESS, ... }"
    log.split("mint: ")
        .nth(1)?
        .split(',')
        .next()
        .map(|s| s.trim().to_string())
}

/// Обнаружение MEV-паттернов
fn detect_mev_pattern(log: &str) -> bool {
    // Паттерны для различных MEV-стратегий
    let patterns = [
        "Instruction: Swap",          // Арбитраж
        "Instruction: AddLiquidity",   // Ликвидность
        "Instruction: CreatePool",     // Новая пул
        "Instruction: FlashLoan",      // Флэш-займы
        "price impact high",           // Высокое влияние на цену
        "amount in: 0",                // Потенциальный фронтран
    ];
    
    patterns.iter().any(|p| log.contains(p))
}