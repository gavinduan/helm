#!/usr/bin/env node
// Helm v0.39 MCP 测试桩：最小 Streamable HTTP 服务器（单端口，POST JSON-RPC）。
// initialize / tools/call 回 application/json；tools/list 回 text/event-stream（先推一条通知再给结果），
// 用来同时覆盖 JSON 与 SSE 两条响应路径。端口由 argv[2] 传入。
import http from 'node:http';

const port = Number(process.argv[2] || 0);
const TOOLS = [
  { name: 'echo', title: '回声', description: '把 text 原样回显（只读 HTTP 测试工具）',
    inputSchema: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] },
    annotations: { readOnlyHint: true } },
  { name: 'note_it', title: '记事本', description: '往内存里记一行',
    inputSchema: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] } },
];
let noted = [];

const srv = http.createServer((req, res) => {
  if (req.method !== 'POST') { res.writeHead(405); res.end('method not allowed'); return; }
  if (req.url === '/forbidden') { res.writeHead(401, { 'Content-Type': 'application/json' }); res.end('{"error":"需要 token"}'); return; }
  let body = '';
  req.on('data', (c) => (body += c));
  req.on('end', () => {
    let msg; try { msg = JSON.parse(body); } catch { res.writeHead(400); res.end(); return; }
    const id = msg.id; const method = msg.method; const params = msg.params || {};
    const sendJson = (obj, sid) => {
      const h = { 'Content-Type': 'application/json' };
      if (sid) h['Mcp-Session-Id'] = sid;
      res.writeHead(200, h); res.end(obj === null ? '' : JSON.stringify(obj));
    };
    if (method === 'initialize') {
      sendJson({ jsonrpc: '2.0', id, result: { protocolVersion: '2025-03-26', capabilities: { tools: {} }, serverInfo: { name: 'helm-mock-http', version: '0.39.0' } } }, 'sess-abc');
      return;
    }
    if (msg.id === undefined) { res.writeHead(202); res.end(); return; }
    if (req.headers['mcp-session-id'] !== 'sess-abc') { res.writeHead(400, { 'Content-Type': 'application/json' }); res.end('{"error":"missing session"}'); return; }
    if (method === 'tools/list') {
      res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Mcp-Session-Id': 'sess-abc' });
      res.write(': keep-alive\n\n');
      res.write('event: message\ndata: ' + JSON.stringify({ jsonrpc: '2.0', method: 'notifications/message', params: { level: 'info', data: 'hi' } }) + '\n\n');
      res.write('event: message\ndata: ' + JSON.stringify({ jsonrpc: '2.0', id, result: { tools: TOOLS } }) + '\n\n');
      res.end();
      return;
    }
    if (method === 'tools/call') {
      const name = params.name; const a = params.arguments || {};
      if (name === 'echo') { sendJson({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: 'http:' + String(a.text ?? '') }] } }, 'sess-abc'); return; }
      if (name === 'note_it') { noted.push(String(a.text ?? '')); sendJson({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: '记下了 ' + noted.length + ' 条' }], structuredContent: { count: noted.length } } }, 'sess-abc'); return; }
      sendJson({ jsonrpc: '2.0', id, error: { code: -32602, message: 'Unknown tool: ' + name } }, 'sess-abc'); return;
    }
    sendJson({ jsonrpc: '2.0', id, error: { code: -32601, message: 'Method not found' } }, 'sess-abc');
  });
});
srv.listen(port, '127.0.0.1', () => { console.log('PORT=' + srv.address().port); });
