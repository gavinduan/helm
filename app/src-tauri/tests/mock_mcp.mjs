#!/usr/bin/env node
// Helm v0.39 MCP 测试桩：一个最小的 stdio MCP 服务器（JSON-RPC 2.0，按行分隔）。
// 只给单测与真机验收用（不随安装包发布）：回声 / 记账相加 / 永不返回 / 延迟 / 报错。
import readline from 'node:readline';

const TOOLS = [
  { name: 'echo', title: '回声', description: '把 text 原样回显（只读测试工具）',
    inputSchema: { type: 'object', properties: { text: { type: 'string', description: '要回显的文字' } }, required: ['text'] },
    annotations: { title: '回声', readOnlyHint: true } },
  { name: 'add', title: '记账相加', description: '把两个数相加并记进服务器内存里的账本（会改状态）',
    inputSchema: { type: 'object', properties: { a: { type: 'number' }, b: { type: 'number' } }, required: ['a', 'b'] },
    annotations: { title: '记账相加' } },
  { name: 'boom', title: '故意报错', description: '总是返回 isError=true，用来测失败路径',
    inputSchema: { type: 'object', properties: {} }, annotations: { title: '故意报错' } },
  { name: 'slow', title: '慢工具', description: '延迟 delayMs 毫秒后返回',
    inputSchema: { type: 'object', properties: { delayMs: { type: 'integer' } } }, annotations: { title: '慢工具', readOnlyHint: true } },
  { name: 'hang', title: '挂起', description: '永远不返回，用来测试超时',
    inputSchema: { type: 'object', properties: {} }, annotations: { title: '挂起', readOnlyHint: true } },
];

let ledger = 0;
function send(obj) { process.stdout.write(JSON.stringify(obj) + '\n'); }
function handle(msg) {
  const id = msg.id; const method = msg.method; const params = msg.params || {};
  if (method === 'initialize') {
    send({ jsonrpc: '2.0', id, result: { protocolVersion: params.protocolVersion || '2025-06-18', capabilities: { tools: { listChanged: false } }, serverInfo: { name: 'helm-mock', version: '0.39.0' } } });
    return;
  }
  if (method === 'notifications/initialized') { return; }
  if (method === 'ping') { if (id !== undefined) send({ jsonrpc: '2.0', id, result: {} }); return; }
  if (method === 'tools/list') { send({ jsonrpc: '2.0', id, result: { tools: TOOLS } }); return; }
  if (method === 'tools/call') {
    const name = params.name; const a = params.arguments || {};
    if (name === 'echo') { send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: String(a.text ?? '') }], isError: false } }); return; }
    if (name === 'add') {
      const sum = Number(a.a || 0) + Number(a.b || 0); ledger += sum;
      send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: '和是 ' + sum + '；账本累计 ' + ledger }], structuredContent: { sum, ledger }, isError: false } });
      return;
    }
    if (name === 'boom') { send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: '爆炸了：模拟工具报错' }], isError: true } }); return; }
    if (name === 'slow') { setTimeout(() => send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: '慢慢来也到了' }] } }), Number(a.delayMs || 100)); return; }
    if (name === 'hang') { return; }
    send({ jsonrpc: '2.0', id, error: { code: -32602, message: 'Unknown tool: ' + name } }); return;
  }
  if (id !== undefined) send({ jsonrpc: '2.0', id, error: { code: -32601, message: 'Method not found: ' + method } });
}
const rl = readline.createInterface({ input: process.stdin });
rl.on('line', (line) => {
  const t = line.trim(); if (!t) return;
  let msg; try { msg = JSON.parse(t); } catch { send({ jsonrpc: '2.0', id: null, error: { code: -32700, message: 'Parse error' } }); return; }
  if (Array.isArray(msg)) msg.forEach(handle); else handle(msg);
});
