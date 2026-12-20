#!/usr/bin/env python3
"""Benchmark Python (mathewsls/mcp-postgresql) vs Rust (este repo) vía stdio JSON-RPC.

Uso: python3 bench/bench.py <ruta-repo-python> <binario-rust> <salida.json>
Requiere Postgres en localhost:5433 (postgres/test) con la tabla `clientes` (ver README).
"""
import json, subprocess, os, time, statistics, sys

ENV = dict(os.environ, DB_HOST="localhost", DB_PORT="5433", DB_NAME="postgres", DB_USER="postgres",
           DB_PASSWORD="test", DB_SSLMODE="disable", MAX_ROWS="100000", RUST_LOG="error")
SERVERS = {
    "python": ([f"{sys.argv[1]}/.venv/bin/python", "main.py"], sys.argv[1]),
    "rust":   ([sys.argv[2]], None),
}
ITER = 100
SCEN = [
    ("get_schema (31 tablas)", "get_schema", {}),
    ("SELECT 1 fila por PK", "execute_query", {"sql": "SELECT * FROM clientes WHERE id = 42"}),
    ("SELECT 500 filas", "execute_query", {"sql": "SELECT * FROM clientes ORDER BY id LIMIT 500"}),
    ("SELECT 10k filas", "execute_query", {"sql": "SELECT * FROM clientes ORDER BY id LIMIT 10000"}),
    ("Agregación (100k filas)", "execute_query", {"sql": "SELECT activo, count(*), avg(saldo) FROM clientes GROUP BY activo"}),
]

class Client:
    def __init__(self, cmd, cwd):
        self.t0 = time.perf_counter()
        self.p = subprocess.Popen(cmd, cwd=cwd, env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, bufsize=1)
        self.id = 0
    def send(self, method, params=None, notify=False):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None: msg["params"] = params
        if not notify:
            self.id += 1; msg["id"] = self.id
        self.p.stdin.write(json.dumps(msg) + "\n"); self.p.stdin.flush()
        return None if notify else self.id
    def recv(self, rid):
        while True:
            line = self.p.stdout.readline()
            r = json.loads(line)
            if r.get("id") == rid: return r, len(line)
    def call(self, method, params):
        return self.recv(self.send(method, params))
    def init(self):
        r, _ = self.call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "bench", "version": "0"}})
        self.send("notifications/initialized", notify=True)
        return time.perf_counter() - self.t0
    def mem(self):
        st = open(f"/proc/{self.p.pid}/status").read()
        g = lambda k: int(next(l for l in st.splitlines() if l.startswith(k)).split()[1]) / 1024
        return g("VmRSS:"), g("VmHWM:")
    def close(self):
        self.p.stdin.close(); self.p.wait(timeout=10)

def pct(xs, q):
    xs = sorted(xs); return xs[min(len(xs)-1, int(round(q*(len(xs)-1))))]

res = {}
for name, (cmd, cwd) in SERVERS.items():
    r = res[name] = {}
    # arranque en frío
    starts = []
    for _ in range(10):
        c = Client(cmd, cwd); starts.append(c.init()); c.close()
    r["startup_ms"] = statistics.median(starts) * 1000
    c = Client(cmd, cwd); c.init()
    r["rss_idle"] = c.mem()[0]
    lst, _ = c.call("tools/list", {})
    for label, tool, args in SCEN:
        lat = []; size = 0
        n = ITER if "10k" not in label else 30
        c.call("tools/call", {"name": tool, "arguments": args})  # warmup
        for _ in range(n):
            t = time.perf_counter()
            resp, size = c.call("tools/call", {"name": tool, "arguments": args})
            lat.append((time.perf_counter() - t) * 1000)
            assert not resp.get("result", {}).get("isError"), (name, label, resp)
        r[label] = dict(p50=statistics.median(lat), p95=pct(lat, .95), mean=statistics.mean(lat), kb=size/1024)
    # ráfaga concurrente: 50 peticiones sin esperar
    q = {"name": "execute_query", "arguments": {"sql": "SELECT * FROM clientes ORDER BY id LIMIT 500"}}
    t = time.perf_counter()
    ids = [c.send("tools/call", q) for _ in range(50)]
    pending = set(ids)
    while pending:
        pending.discard(json.loads(c.p.stdout.readline()).get("id"))
    r["burst50_ms"] = (time.perf_counter() - t) * 1000
    r["rss_after"], r["rss_peak"] = c.mem()
    c.close()

json.dump(res, open(sys.argv[3], "w"), indent=1)
print(json.dumps(res, indent=1))
