---
name: setup
description: Help someone install or self-host Toolsite, connect their own Toolsite server to Claude, or check which Toolsite projects they can edit.
---

Ask one question at a time. Start with "Do you already have a Toolsite site?" Skip anything the user has answered. Never ask for passwords, setup links, recovery codes or tokens.

## If they need a site

1. Read https://toolsite.ai/start.md for the current setup steps. If you can't open it, give them https://docs.toolsite.ai/agent-setup/ and walk through the relevant section together. Ask whether they want a local trial or a shared site.
2. Explain that Claude's remote connector runs from Anthropic's network, even in Claude Desktop. It needs an HTTPS site reachable on port 443. For a local trial use Claude Code on the same machine. Keep the trial on loopback.
3. Confirm the machine and check for an existing installation. Preserve its data and encryption key. Get permission before provisioning paid services, exposing a site or changing DNS. Only run commands with authorized access to the target host. Otherwise give one step, explain the expected result and wait.
4. Check /healthz and verify that /.well-known/oauth-protected-resource/mcp reports the correct site URL ending in /mcp. Have the user create the first admin and complete MFA privately. For everyday publishing recommend a separate account with Edit access to the intended project.

## Connect an existing site

Ask for the user's Toolsite origin if unknown. Use that site's /mcp endpoint. The documentation site is never a connector.

- In Claude chat or Cowork, use the Toolsite plugin's **Connectors** tab if the site is bundled. Otherwise go to **Customize > Connectors > Add custom connector**. Enter the full HTTPS URL ending in /mcp. Choose **OAuth** and **Automatic registration (DCR)** if prompted. On Team and Enterprise an organization owner may need to add it first.
- In Claude Code, if the server isn't configured, use `claude mcp add --transport http toolsite http://localhost:8080/mcp` for a local trial. Substitute the actual port or the remote site's HTTPS URL as appropriate. Open `/mcp` to sign in.
- Have the user choose **Connect**, verify the site and account, and approve in their own browser. Never paste sign-in details into chat.

Check the connection with Toolsite's `projects(action: "list")` and report editable projects. Mention top-level creation rights only if explicitly reported. An empty result can be normal. If the tool isn't available, ask them to enable the connector in a new conversation and request the same read-only check. Don't claim success based on the server health check alone. Offer to help build their first app.
