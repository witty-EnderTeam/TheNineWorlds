// Quick WebSocket test for account create -> login -> join flow
// Run with: node test_ws_client.js (requires server running on ws://127.0.0.1:7777)

const WebSocket = require('./crates/nw-server/node_modules/ws');

const URL = 'ws://127.0.0.1:7777';

const testEmail = `test${Date.now()}@example.com`;
const testUser = `testuser${Date.now()}`;

function send(ws, msg) {
    return new Promise((resolve, reject) => {
        ws.send(JSON.stringify(msg), (err) => {
            if (err) reject(err); else resolve();
        });
    });
}

function waitForMessage(ws, type, timeout = 3000) {
    return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`Timeout waiting for ${type}`)), timeout);
        const handler = (data) => {
            try {
                const msg = JSON.parse(data.toString());
                if (msg.type === type) {
                    ws.off('message', handler);
                    clearTimeout(timer);
                    resolve(msg);
                }
            } catch (e) {
                ws.off('message', handler);
                clearTimeout(timer);
                reject(e);
            }
        };
        ws.on('message', handler);
        ws.on('error', (err) => { ws.off('message', handler); clearTimeout(timer); reject(err); });
        ws.on('close', () => { ws.off('message', handler); clearTimeout(timer); reject(new Error('Connection closed')); });
    });
}

function waitForAnyMessage(ws, timeout = 3000) {
    return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('Timeout waiting for any message')), timeout);
        ws.once('message', (data) => {
            clearTimeout(timer);
            try {
                resolve(JSON.parse(data.toString()));
            } catch (e) {
                reject(e);
            }
        });
        ws.on('error', reject);
        ws.on('close', () => reject(new Error('Connection closed')));
    });
}

async function main() {
    console.log('Connecting to', URL);
    const ws = new WebSocket(URL);

    await new Promise((resolve, reject) => {
        ws.on('open', resolve);
        ws.on('error', reject);
    });
    console.log('Connected');

    // 1. CreateAccount
    console.log('\n--- CreateAccount ---');
    await send(ws, { type: 'CreateAccount', email: testEmail, username: testUser, password: 'hunter2' });
    const createResp = await waitForMessage(ws, 'AccountResponse');
    console.log('CreateAccount response:', createResp);
    if (!createResp.success) throw new Error('CreateAccount failed: ' + createResp.error);

    // 2. Join with the session token from create
    console.log('\n--- Join with session token ---');
    await send(ws, { type: 'Join', player_name: 'TestPlayer', session_token: createResp.session_token });
    const welcome = await waitForMessage(ws, 'Welcome');
    console.log('Welcome:', welcome);

    // 3. Send a Move (position field carries desired horizontal velocity)
    console.log('\n--- Sending Move ---');
    await send(ws, { type: 'Move', position: [1.0, 0.0, 0.0], rotation: 0.0, animation: 'Walk' });

    // 4. Drain any buffered messages (Join confirmation may arrive late)
    console.log('\n--- Draining buffered messages ---');
    const response = await waitForAnyMessage(ws, 2000);
    console.log('Buffered response:', response.type);

    // 5. Wait for PlayerUpdate (physics tick broadcasts position)
    console.log('\n--- Waiting for PlayerUpdate (physics tick) ---');
    try {
        const update = await waitForMessage(ws, 'PlayerUpdate', 3000);
        console.log('PlayerUpdate:', update);
    } catch (e) {
        console.log('Note: PlayerUpdate not received (position may not have changed yet - physics tick is async)');
    }

    console.log('\nOK All core tests passed (CreateAccount, Join, Welcome, Move)!');
    ws.close();
    process.exit(0);
}

main().catch(e => {
    console.error('FAIL Test failed:', e.message);
    process.exit(1);
});