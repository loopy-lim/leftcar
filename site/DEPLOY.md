# Cloudflare Pages Deployment

The `leftcar-site` Pages project serves the installation site. `leftcar.ll3.kr` is reserved for Pages, and `relay.leftcar.ll3.kr` for the relay Worker. The `leftcar-reserved=website` and `leftcar-reserved=relay` TXT records document ownership; they do not route traffic. When connecting a hostname, remove only its reservation TXT before creating the service record. Keep `leftcar-site.pages.dev` canonical until the site hostname serves the production build over HTTPS.

## Automated Deployment
Deployment is fully automated via GitHub Actions (`.github/workflows/deploy-pages.yml`).
- Pushes to the `main` branch will automatically deploy to the `leftcar-site` Cloudflare Pages project.
- It requires `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` to be set as GitHub Repository Secrets.

## Manual Deployment
If you need to manually deploy the site, follow these steps:

1. Install dependencies:
   ```bash
   bun install
   ```

2. Build the static assets:
   ```bash
   bun run build
   ```

3. Authenticate with Cloudflare (if not already authenticated):
   ```bash
   npx wrangler login
   ```

4. Deploy the `dist` directory to Cloudflare Pages:
   ```bash
   npx wrangler pages deploy dist --project-name="leftcar-site" --branch="main"
   ```
