# Moto Dev Center Web

SvelteKit + Svelte 5 + TypeScript static SPA for Moto Dev Center.

See the repository [README](../README.md) for full setup and workflow instructions. From the repository root, prefer the Just recipes (`just dev-web`, `just check`, `just build`). If running commands directly from this directory, use Bun:

```bash
bun install
bun run dev -- --host 0.0.0.0
bun run check
bun run lint
bun run build
```

Development proxies `/api` to `http://127.0.0.1:3000` unless `MOTO_API_PROXY_TARGET` is set. `PUBLIC_API_BASE_URL` is optional and is inlined into the static production build when set before `bun run build`; leave it empty to use same-origin `/api` requests.

Production output is written to `build/` and must be served with an `index.html` fallback for client-side routes.
