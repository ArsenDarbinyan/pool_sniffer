const express = require('express');
const ngrok = require('ngrok');
const axios = require('axios');
const app = express();
const port = 3000;

// Конфигурация
const HELIUS_API_KEY = 'e6fa031e-699e-49ed-9672-4582bdb4950d';
const TRADER_WALLET = '4vJfp62jEzcYFnQ11oBJDgj6ZFrdEwcBBpoadNTpEWys';

app.use(express.json());

app.post('/webhook', (req, res) => {
  try {
    console.log('\n=== НОВАЯ ТРАНЗАКЦИЯ ===');
    const tx = req.body;
    
    // Основная информация
    console.log(`🔖 Сигнатура: ${tx.signature}`);
    console.log(`🕒 Дата: ${new Date(tx.timestamp * 1000).toLocaleString()}`);
    console.log(`💸 Комиссия: ${tx.fee / 1000000000} SOL`);
    
    // Изменения баланса
    if (tx.tokenBalances?.length) {
      console.log('\n💰 Изменения баланса:');
      tx.tokenBalances.forEach(balance => {
        const change = (balance.postBalance - balance.preBalance) / 1000000000;
        console.log(`- ${balance.mint}: ${change} SOL`);
      });
    }
    
    // Детали инструкций
    if (tx.instructions?.length) {
      console.log('\n⚙️ Инструкции:');
      tx.instructions.forEach((inst, i) => {
        console.log(`${i + 1}. Программа: ${inst.programId}`);
        console.log(`   Тип: ${inst.name || 'Неизвестно'}`);
        if (inst.accounts) {
          console.log(`   Аккаунты: ${inst.accounts.join(', ')}`);
        }
      });
    }
    
    console.log('='.repeat(40));
    res.status(200).send('OK');
  } catch (error) {
    console.error('Ошибка обработки транзакции:', error);
    res.status(500).send('Internal Server Error');
  }
});

async function start() {
  try {
    // Запуск сервера
    const server = app.listen(port, () => {
      console.log(`🖥️ Локальный сервер запущен на порту ${port}`);
    });

    // Запуск ngrok
    console.log('🚀 Запуск ngrok...');
    const url = await ngrok.connect(port);
    console.log(`🌐 Публичный URL: ${url}/webhook`);

    // Регистрация вебхука в Helius
    console.log('📡 Регистрация вебхука в Helius...');
    const webhookResponse = await axios.post(
      `https://api.helius.xyz/v0/webhooks?api-key=${HELIUS_API_KEY}`,
      {
        webhookURL: `${url}/webhook`,
        accountAddresses: [TRADER_WALLET],
        transactionTypes: ["ANY"],
        webhookType: "enhanced"
      }
    );

    console.log('✅ Вебхук успешно зарегистрирован!');
    console.log('🕵️‍♂️ Ожидание транзакций... (Ctrl+C для остановки)\n');

    // Обработка остановки
    process.on('SIGINT', async () => {
      console.log('\n🛑 Остановка сервера...');
      await ngrok.disconnect();
      await ngrok.kill();
      server.close();
      process.exit();
    });

  } catch (error) {
    console.error('Ошибка запуска:', error.response?.data || error.message);
    process.exit(1);
  }
}

start();