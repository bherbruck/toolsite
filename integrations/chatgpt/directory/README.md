# Toolsite for the OpenAI directory

Publisher working materials for ChatGPT and Codex. No template access, approval or publication is implied. The target flow is **Find Toolsite → Connect → enter the site's MCP URL → sign in on that site**. Enterprise administrators may configure the site for a workspace.

## Ask about eligibility first

OpenAI limits [plugin templates](https://developers.openai.com/plugins/build/plugins/#package-plugin-templates) to trusted developers with an established relationship. The published instructions do not identify a self-service template application. The [review guide](https://developers.openai.com/plugins/deploy/app-review/#getting-help) directs pre-submission questions to [OpenAI Support](https://help.openai.com/en/articles/6614161-how-can-i-contact-support). Use the chat bubble on [help.openai.com](https://help.openai.com/), or ask an existing OpenAI representative to route the request. Include the submitting organization and any assigned plugin ID privately. Support can clarify eligibility. Opening a ticket does not grant access.

### Message draft

> Could you confirm eligibility for OpenAI plugin templates for Toolsite and direct us to the team that approves access? We maintain [Toolsite](https://toolsite.ai), an open-source platform for building and publishing internal apps. Each customer runs their own MCP server. We want users to find Toolsite in the directory, enter their own HTTPS URL ending in /mcp and authorize directly with that site using OAuth with dynamic client registration and PKCE. Toolsite does not need a shared proxy.
>
> Can a published template accept unrelated customer-owned domains, including subdomains such as tools.example.com? Which URL patterns and ownership checks apply, and what review environment and credentials should we provide for this model? [Source](https://github.com/bherbruck/toolsite) · [Connection guide](https://docs.toolsite.ai/plugins/)

## Review the tool set before submission

The general `/mcp` endpoint includes tools that accept setting values (`app_settings`), manage deployment and device credentials, and call arbitrary app tools. OpenAI's [restricted data policy](https://developers.openai.com/plugins/plugin-guidelines/#42-data-collection) covers API keys, passwords and other authentication secrets. Keep credentials out of chat and use the Toolsite Secrets tab. Before submitting, confirm which tools the directory will allow and exclude any that can process restricted credentials from the reviewed connection. A limited test account alone does not change the tool definitions.

## Prepare a publisher draft

1. Confirm eligibility, domain rules and the approved URL pattern. [mcp.example.json](mcp.example.json) illustrates the OpenAI extension using reserved example domains. It describes one remote server, with separate sample patterns for two- and three-label hostnames. It is **not validated by the portal**. Confirm variable domain labels are permitted before using either pattern. Never treat the example endpoint as a shared Toolsite instance.
2. Use an eligible [verified publisher](https://platform.openai.com/settings/organization/general) and a project that satisfies the [current review requirements](https://developers.openai.com/plugins/deploy/app-review/), including global data residency and Apps Management Write access. Check the developer name against the verified identity.
3. [listing.json](listing.json) contains proposed fields for `extensions["com.openai"]`. Verify the four public URLs and use [icon.png](../../../assets/brand/icon.png) and [avatar.png](../../../assets/brand/avatar.png) as the composer and listing images. Include the connector in the first draft. OpenAI currently does not allow adding MCP to an existing skills-only submission.
4. Review the actual exposed tool set and annotations against [OpenAI’s guidelines](https://developers.openai.com/plugins/plugin-guidelines/#6-tools). In particular, ask how to handle site-specific app tools. The general publishing endpoint includes operations beyond these eight cases. Check that each approved operation is exposed individually, with accurate write and deletion annotations. Review the screenshot panel’s content security policy if included.
5. Run [the reviewer walkthrough](walkthrough.md), adjust expectations to the observed tools and supply a reviewer-accessible recording. Enter any required review credentials privately in the dashboard. OpenAI says the template's illustrative URL needs no credentials. Confirm the separate review requirements for a working instance.
6. Use the [publisher portal](https://platform.openai.com/plugins) for its private upload and automated checks. Resolve required findings, complete the policy attestations, submit for review and publish after approval. Check the [submission instructions](https://developers.openai.com/plugins/deploy/submission/) before uploading. After publication verify that directory search and OAuth work on web and desktop using two independently hosted sites.
