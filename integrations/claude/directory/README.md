# Toolsite for the Claude Connectors Directory

**Submission draft.** A publisher must complete the [developer portal](https://claude.ai/directory/manage) review. This directory contains copy and screenshots for that review. Toolsite has no approval or listing ID recorded here.

## Listing copy

| Portal field | Proposed value |
| --- | --- |
| Name | Toolsite |
| Slug | `toolsite` if available. Check before publishing because the slug is permanent. |
| One-liner | Build internal apps with Claude, review screenshots and publish changes to your team's Toolsite server. |
| Categories | Choose the closest available categories for developer tools and productivity. |
| Website | <https://toolsite.ai/> |
| Documentation | <https://docs.toolsite.ai/plugins/#claude> |
| Privacy | <https://docs.toolsite.ai/privacy/> |
| Terms | <https://docs.toolsite.ai/terms/> |
| Support | <https://docs.toolsite.ai/support/> · [support@toolsite.ai](mailto:support@toolsite.ai) |
| Icon | [Toolsite icon, 512 × 512 PNG](../../../assets/brand/icon.png) |

### Description

Ask Claude to build a tool for your team, such as an order approval form or a shipping report. Choose a project on your Toolsite server, check who can open the app and publish when you're ready.

For an existing app, Claude can read the source and help you make changes. On sites with screenshots enabled, ask for a preview. Select a spot on the screenshot and describe what should change. You can send the request to chat on supported clients or copy it yourself. Selecting a spot doesn't publish an update.

You'll need a Toolsite account and your site's HTTPS connector URL. Sign in to your own site and review the requested permissions. Publishing requires Edit or Manage access to the project. If your team already uses Toolsite, ask your administrator for access.

### Use cases and access

- **Find an app.** List projects, search apps and review source that the account can access.
- **Publish a tool.** Create or update a page or app in a chosen project, preserving the intended audience.
- **Review a change.** Request a screenshot, mark a spot and ask Claude to revise it. Screenshots can include app data. Use sample data when demonstrating the feature.
- **Access type.** Read and write. Depending on permissions and server configuration, tools also manage accounts, access, jobs, app settings, deployment credentials and app databases. Connect a minimally privileged account.

## Carousel

Supply the prompt separately from its image. Each PNG shows only the Toolsite response. The pins in the second and third examples are user selections after the response appeared.

| Image | Prompt |
| --- | --- |
| [Coffee calculator](01-coffee.png) | Show me a screenshot of the coffee calculator so I can check the measurements for two cups. |
| [Order approvals](02-orders.png) | Show me the orders app with a sample draft. I want to point out where a Save draft button would fit. |
| [Shipping report](03-shipping.png) | Show me the Q3 shipping report. I want to mark where to add monthly totals to the chart. |

**Capture conditions.** A local Chromium sandbox rendered the real `ui://toolsite/review-v1.html` resource returned by a disposable Toolsite 0.2.0 server. A mock MCP Apps host supplied tool results with text messaging enabled and external links disabled. The first two previews use [coffee](../../../docs/images/coffee.png) and [orders](../../../docs/images/orders.png) sample fixtures. The third uses an actual `screenshot` result from the [shipping report](../../../examples/static-report/public/index.html) on the disposable site. No customer data or Claude session was used. Confirm the response in Claude and refresh the captures if the client differs.

## Publisher checklist

1. **Ownership.** Sign in to the [developer portal](https://claude.ai/directory/manage) with the paid Claude organization that should own the listing. Confirm the [required role](https://claude.com/docs/directory/publish#confirm-you-can-submit-to-the-directory), publisher identity, review contact and monitored support channel. Open **Submit new → MCP connector**.
2. **Connection.** Provide a reachable HTTPS review site with synthetic data, an enabled browser and a dedicated test account. Use its publishing endpoint ending in `/mcp`. The product website and documentation site do not host a shared publishing endpoint.
3. **Customer addresses.** Ask Anthropic whether independently hosted domains qualify. Their [per-customer URL option](https://claude.com/docs/connectors/building/authentication#servers-with-per-customer-urls) accepts an anchored pattern or a fixed list of URLs. A domain controlled by the publisher could use a pattern such as `^https://[a-z0-9-]+\.tools\.example\.com/mcp$` once provisioned. This is illustrative only. Do not register a catch-all for customer domains. A pattern listing [doesn't support Claude file transfers](https://claude.com/docs/connectors/building/directory-vs-custom#per-tenant-urls).
4. **Authentication.** Require OAuth with dynamic client registration (`oauth_dcr`). Confirm the site's authorization server advertises `registration_endpoint`. Test sign-in, consent and disconnection in Claude. Leave the optional external-link allowlist empty for customer-owned destinations so Claude retains its confirmation prompts.
5. **Tools.** Compare the portal sync to the [tool test sheet](tools.md). Resolve annotation findings, then exercise every exposed tool against disposable data as described in the [review criteria](https://claude.com/docs/connectors/building/review-criteria). Record the actual results privately before making any test attestation.
6. **Listing and compliance.** Confirm the links above are public and accurate. Supply the publisher's actual contacts, review data handling for the submitted service, and check [Anthropic's submission requirements and terms](https://claude.com/docs/connectors/building/submission). Only the authorized publisher can make the required acknowledgments. Keep all credentials out of the submission. Prepare [sandbox access](https://claude.com/docs/connectors/building/testing#prepare-a-test-account-for-verified-review) for a reviewer if requested.
7. **Publication.** Submit for review and track the result in the portal. Per-customer listings require **Verified** status before publication. Anthropic [assesses escalation automatically](https://claude.com/docs/connectors/verification#list-your-own-connector). A Community label alone won't unlock these listings. After approval, select **Publish**, confirm Toolsite appears in Claude's connector search on web and desktop and test a clean connection before announcing.
