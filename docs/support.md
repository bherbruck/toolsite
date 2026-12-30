# Toolsite support

**Trouble signing in or finding an app?** Contact the person or team that runs your Toolsite site. They manage accounts, sign-in providers, project access and data requests. The Toolsite maintainers don’t have access to your installation just because you use the software.

## Connect your assistant

In Toolsite, open **Apps → Connect AI**. Choose [Add to Claude](plugins.md#claude) or [Add to ChatGPT](plugins.md#chatgpt). To connect manually, choose **Copy URL** and add the address as a remote MCP server in [your assistant](getting-started.md#connect-your-assistant). Check your site’s domain before you sign in.

| Problem | What to check |
| --- | --- |
| I can’t find Connect AI | On an empty site the address appears on the Apps page. Otherwise, ask the project owner to check your Edit or Manage access. |
| ChatGPT didn’t open or the address is missing | Copy the URL ending in `/mcp` manually. In [Plugins](https://chatgpt.com/plugins), choose **+ → Add custom MCP server**, paste the URL and choose **OAuth**. |
| The assistant can’t reach my site | Cloud clients need a reachable HTTPS address ending in `/mcp`. For a local trial, use [a local client](getting-started.md#claude-code). |
| I signed in but can’t publish | Check your account and project. Your AI workspace must also allow write tools. |
| I connected the wrong site | Disconnect it in your assistant. Copy the address from the intended site and review the account on the consent screen. |

To test the connection without editing anything, ask “Which Toolsite projects can I edit?”

## Report a bug

Search [GitHub Issues](https://github.com/bherbruck/toolsite/issues) or [open a new issue](https://github.com/bherbruck/toolsite/issues/new). Include the Toolsite version, client, deployment method, what you expected and steps to reproduce with sample data.

Issues are public. Remove private hostnames, personal data and confidential app content. Never post credentials, setup links, recovery codes or unredacted logs.

## Contact the maintainers

For a private report or a question about this website, email [support@toolsite.ai](mailto:support@toolsite.ai). Describe the issue without including sensitive data. For access to, correction of or deletion of records on a Toolsite installation, contact that site’s administrator. See [Privacy](privacy.md) for who handles each type of data.
