export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);

    // 只代理 CLOB API 请求
    // 保留原始路径和查询参数
    const upstreamUrl = new URL(url.pathname + url.search, "https://clob.polymarket.com");

    const upstreamRequest = new Request(upstreamUrl.toString(), {
      method: request.method,
      headers: request.headers,
      body: request.method !== "GET" && request.method !== "HEAD" ? request.body : undefined,
    });

    let response = await fetch(upstreamRequest);

    // 可选：添加 CORS 头
    response = new Response(response.body, response);
    response.headers.set("Access-Control-Allow-Origin", "*");
    response.headers.set("Access-Control-Allow-Methods", "GET, POST, DELETE, OPTIONS");
    response.headers.set("Access-Control-Allow-Headers", "*");

    // 处理 OPTIONS 预检请求
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: response.headers });
    }

    return response;
  },
};
