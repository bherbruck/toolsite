# Toolsite for Claude

## Connect your own server

In chat and Cowork, Claude reaches remote connectors from Anthropic's network, even in the desktop app. Use a site it can reach over HTTPS on port 443. For a localhost trial, keep the server private and [use Claude Code on the same machine](https://docs.toolsite.ai/getting-started/#connect-your-assistant).

1. In [Connectors](https://claude.ai/customize/connectors), choose **Add** and add a custom connector. On Team or Enterprise, an organization owner can do this in [Organization settings](https://claude.ai/admin-settings/connectors).
2. Select **Web** if prompted. Enter your site's URL ending in `/mcp`, such as `https://tools.example.com/mcp`. Choose **OAuth** and **Automatic registration (DCR)**. Add the connector.
3. Each user selects **Connect** and signs in on their Toolsite site. Check the domain and account before approving. An account with Edit access to the intended project is enough for everyday publishing.
4. Ask **“Use the Toolsite connector to list projects I can edit. Don't change anything.”** Look for a successful tool call. A new site can have no projects.

Try **“Use Toolsite to build a coffee calculator in my Operations project. Show me who could open it and wait for approval before publishing.”** Substitute your own project name.

## Directory submission

Use the [developer portal](https://claude.ai/directory/manage) to submit an MCP connector. A [per-customer URL pattern](https://claude.com/docs/connectors/building/authentication#servers-with-per-customer-urls) supports OAuth dynamic registration and requires a Verified listing before publication. Confirm which customer-owned hosts Anthropic will accept.

[Listing draft, screenshots and tool checks](directory/README.md)
