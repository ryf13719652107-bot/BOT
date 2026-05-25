# === PolyBot 开发模式快速启动 ===
# 使用方式: source dev.sh

export POLY_PRIVATE_KEY="你的私钥填这里"
export RUST_LOG="info"
export REDIS_URL="redis://127.0.0.1:6379"

echo "=== 环境变量已设置 ==="
echo "POLY_PRIVATE_KEY: ${POLY_PRIVATE_KEY:0:10}... (已隐藏)"
echo "RUST_LOG: $RUST_LOG"
echo "REDIS_URL: $REDIS_URL"
echo ""
echo "=== 可用命令 ==="
echo "  cargo run --bin poly-bot-core      # 启动核心引擎"
echo "  cargo run --bin poly-bot-api       # 启动API网关(3001端口)"
echo "  cd poly-bot-frontend && npm run dev  # 启动前端(3000端口)"
