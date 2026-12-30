# Toolsite documentation

[Build your first app](getting-started.md) · [Set up a site with an agent](agent-setup.md) · [Deployment options](../deploy/README.md) · [Full reference](reference.md)

| Task | Guide |
| --- | --- |
| Set up my assistant or fix a connection | [Getting started](getting-started.md) · [Troubleshooting](getting-started.md#troubleshooting) |
| Give an agent the build instructions | [Agent guide](../templates/guide.md) · [Toolsite skill](../.claude/skills/toolsite/SKILL.md) |
| Publish from a terminal or connect a repository | [CLI](reference.md#the-cli) · [Publishing](reference.md#publishing) · [GitHub](reference.md#github) |
| Add data and backend logic | [Server-side code](reference.md#server-side-code) · [Files](reference.md#files) · [Scheduled work](reference.md#scheduled-work) |
| Manage permissions | [Accounts](reference.md#accounts) · [Projects](reference.md#projects-and-scopes) · [Access](reference.md#gates) |
| Operate a site | [Deployment checks](reference.md#deployment-checks) · [Configuration](reference.md#environment-variables) · [Backups](backup.md) · [Monitoring](monitoring.md) |
| Use the logo or share Toolsite | [Brand assets](../assets/brand/) |

## Example apps

| Example | What to try |
| --- | --- |
| [Orders](../examples/orders/) | Submit a draft for approval or create one through [the app's MCP connector](reference.md#app-tools). |
| [Inventory](../examples/inventory-policies/) | Check stock in chat. [Row-level policies](reference.md#row-level-access) limit each person to their warehouse. |
| [Live board](../examples/live-board/) | Open the board in two browsers and watch changes appear over [WebSockets](reference.md#live-connections). |
| [Photo gallery](../examples/blob-gallery/) | Upload a photo and retrieve it from the app's file storage. |
| [MQTT broker](../examples/mqtt-broker/) and [syslog](../examples/syslog/) | Connect devices using [TCP or UDP ports](reference.md#tcp-and-udp) assigned by the site owner. |

[All examples](../examples/) · [Back to Toolsite](../README.md)
