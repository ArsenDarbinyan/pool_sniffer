// use solana_client::nonblocking::pubsub_client::PubsubClient;
// use solana_client::rpc_config::{RpcTransactionLogsConfig, RpcTransactionLogsFilter};
// use solana_client::rpc_response::RpcLogsResponse;
// use futures_util::StreamExt;

// #[tokio::main]
// async fn main() {
//     let url = "wss://mainnet.helius-rpc.com/?api-key=e6fa031e-699e-49ed-9672-4582bdb4950d";

//     println!("[*] Подключаемся к Jito WebSocket: {}", url);

//     // Подключаем клиента
//     let client = PubsubClient::new(url)
//         .await
//         .expect("❌ Не удалось подключиться к WebSocket");

//     // Фильтр логов
//     let filter = RpcTransactionLogsFilter::All;
//     let config = RpcTransactionLogsConfig { commitment: None };

//     // Подписка на логи: получаем кортеж (stream, unsubscribe_fn)
//     let (mut logs_stream, _unsubscribe) = client
//         .logs_subscribe(filter, config)
//         .await
//         .expect("❌ Не удалось подписаться на логи");

//     println!("[*] Подписка успешна. Ожидаем события...");

//     // Чтение событий из потока
//     while let Some(log) = logs_stream.next().await {
//         println!("\n[+] Получен лог:");
//         println!("{:#?}", log);
//     }
// }
// main.rs
mod listener;

use listener::{ListenerConfig, ListenerChannels};
use tokio::sync::mpsc;
use log::info;

#[tokio::main]
async fn main() {
    // Инициализация логгера
    env_logger::Builder::from_default_env()
        .format_timestamp_micros()
        .init();
    
    info!("Starting MEV Bot...");
    
    // Создание каналов для межмодульного взаимодействия
    let (tx_new_tx, mut rx_new_tx) = mpsc::channel(100);
    let (tx_mints, mut rx_mints) = mpsc::channel(100);
    let (tx_mev, mut rx_mev) = mpsc::channel(100);
    
    // Конфигурация слушателя
    let config = ListenerConfig {
        rpc_ws_url: "wss://api.mainnet-beta.solana.com".to_string(),
        tracked_programs: vec![
            // SPL Token
            "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA".parse().unwrap(),
            // Raydium
            "675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8".parse().unwrap(),
        ],
        log_file: "mev_bot.log".to_string(),
    };
    
    let channels = ListenerChannels {
        new_transactions: tx_new_tx,
        token_mints: tx_mints,
        mev_opportunities: tx_mev,
    };
    
    // Запуск слушателя в отдельной задаче
    tokio::spawn(async move {
        listener::start_listener(config, channels).await;
    });
    
    // Обработка событий от слушателя
    tokio::spawn(async move {
        while let Some(signature) = rx_new_tx.recv().await {
            info!("New transaction: {}", signature);
        }
    });
    
    tokio::spawn(async move {
        while let Some(mint) = rx_mints.recv().await {
            info!("New token mint: {}", mint);
            // Здесь будет логика анализа токена
        }
    });
    
    tokio::spawn(async move {
        while let Some(mev_opp) = rx_mev.recv().await {
            info!("MEV opportunity: {}", mev_opp);
            // Здесь будет логика исполнения MEV-стратегии
        }
    });
    
    // Бесконечное ожидание
    tokio::signal::ctrl_c().await.unwrap();
    info!("Shutting down MEV bot");
}