# Toolsite for Claude

[Download the Toolsite plugin](https://github.com/bherbruck/toolsite/raw/refs/heads/main/integrations/claude/toolsite.zip) for Claude on the web, Claude Desktop and Cowork. Toolsite maintains this plugin and distributes it directly. It includes two skills, **setup** and **publish**.

## Install

1. Open [Your plugins](https://claude.ai/customize/plugins/yours) in Claude. Choose **Add > Upload plugin** and select the ZIP.
2. Start a new conversation and ask **“Use Toolsite setup to help me host my own site. Ask one question at a time.”** Already have a site? Skip to the connection steps below.
3. Claude can walk you through [self-hosting](https://toolsite.ai/start.md) even before it has access to a server. Run the first admin setup yourself and keep the sign-in link and recovery codes private.

## Connect your own server

The download contains no server address. In chat and Cowork, Claude reaches remote connectors from Anthropic's network, even in the desktop app. Use a site it can reach over HTTPS on port 443. For a localhost trial, keep the server private and [use Claude Code on the same machine](https://docs.toolsite.ai/getting-started/#connect-your-assistant).

1. In [Connectors](https://claude.ai/customize/connectors), choose **Add** and add a custom connector. On Team or Enterprise, an organization owner can do this in [Organization settings](https://claude.ai/admin-settings/connectors).
2. Select **Web** if prompted. Enter your site's URL ending in `/mcp`, such as `https://tools.example.com/mcp`. Choose **OAuth** and **Automatic registration (DCR)**. Add the connector.
3. Each user selects **Connect** and signs in on their Toolsite site. Check the domain and account before approving. An account with Edit access to the intended project is enough for everyday publishing.
4. Ask **“Use the Toolsite connector to list projects I can edit. Don't change anything.”** Look for a successful tool call. A new site can have no projects.

Try **“Use Toolsite publish to build a coffee calculator in my Operations project. Show me who could open it and wait for approval before publishing.”** Substitute your own project name.

## Bundle a connector for your team

Claude chat only loads bundled remote connectors with a fixed URL. To include your own site, run this from the repository's `integrations/claude` directory with Python 3. Replace the example URL and choose a private output path.

```sh
python3 package.py --url https://tools.example.com/mcp --output ~/toolsite-team.zip
```

Share this ZIP privately in place of the general download. It contains your hostname. Open the installed plugin's **Connectors** tab to add or connect the server. Each user still approves OAuth individually.

## Maintenance

Run `python3 package.py` after editing the skills to rebuild the general ZIP, then `python3 -B test_package.py`. To check the finished package with Claude Code, unpack it into a fresh directory and run `claude plugin validate` on that directory.

See Anthropic's [plugin format](https://claude.com/docs/plugins/build), [platform support](https://claude.com/docs/plugins/platform-support) and [custom connector guide](https://claude.com/docs/connectors/custom/add-unlisted).
