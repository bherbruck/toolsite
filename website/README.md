# Toolsite website

This directory builds the [homepage](https://toolsite.ai) and [documentation](https://docs.toolsite.ai) as separate static sites. Neither site needs a Toolsite server, tokens or a database. The examples on the homepage use screenshots from the repository.

## Edit and preview

Use Node.js 24. From the repository root run the following commands.

```sh
cd website
npm ci
npm test
npm run build -- --local
```

Run the two servers in separate terminals in `website/`.

```sh
python3 -m http.server 8080 --bind 127.0.0.1 --directory dist/site
python3 -m http.server 8081 --bind 127.0.0.1 --directory dist/docs
```

Open [the homepage](http://localhost:8080) or [the guides](http://localhost:8081). Rebuild after changes. The local flag switches navigation between those two origins.

- Edit the landing page in [landing.mjs](landing.mjs). Both sites use [style.css](style.css), [site.js](site.js) and the [brand assets](../assets/brand/).
- [The setup prompt](https://toolsite.ai/#setup) points to [start.md](https://toolsite.ai/start.md). Edit [the agent guide](../docs/agent-setup.md) to update both formats. The build expands relative links for assistants.
- Edit guides in [docs](../docs/) and [deploy](../deploy/). The build renders the Markdown, copies images, rewrites links and indexes headings for search. Design notes and repository files stay on GitHub.
- Add navigation entries in [build.mjs](build.mjs). [Content tests](content.test.mjs) check that links and heading anchors resolve.

## Production on Cloudflare Pages

Both [Pages projects](https://developers.cloudflare.com/pages/configuration/monorepos/) deploy from `main` in this repository. Both use the repository root, no framework preset, `NODE_VERSION=24` and the same build command.

```sh
npm ci --prefix website && npm test --prefix website && npm run build --prefix website
```

| Project | Output directory | Custom domain |
| --- | --- | --- |
| toolsite-home | `website/dist/site` | `toolsite.ai` |
| toolsite-docs | `website/dist/docs` | `docs.toolsite.ai` |

Each project publishes only its own output directory, including a sitemap and a custom 404 page. Check the latest deployment and its commit in [Workers & Pages](https://dash.cloudflare.com/?to=/:account/workers-and-pages).

## Traffic and performance

Open [Cloudflare Web Analytics](https://dash.cloudflare.com/?to=/:account/web-analytics) and select `toolsite.ai` or `docs.toolsite.ai`. Filter by hostname to exclude traffic to staging URLs. Page views, visits, referrers and Core Web Vitals are measured in browsers that load the analytics script. Use the zone’s HTTP traffic dashboard for requests and bandwidth, including clients without JavaScript.

Each Pages project adds its own analytics script at deployment. Keep the script and reporting origins in [the content security policy](_headers). Adding another snippet to the HTML or enabling automatic injection across the zone can double-count views. Local builds do not include analytics.
