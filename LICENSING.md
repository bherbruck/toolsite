# Licensing Toolsite and your apps

Copyright (c) Toolsite contributors

**You can sell an app built on Toolsite and keep its source private.** You choose the terms for your own code. The [application exception](APPLICATION-EXCEPTION.md) covers using Toolsite through its application interfaces. You do not owe Toolsite a royalty for an app sale.

## What each license covers

| Material | Terms |
| --- | --- |
| Toolsite server, MCP server, WebAssembly host, platform UI, CLI implementation and other original repository material unless marked otherwise | [GNU AGPL version 3 only](LICENSE) with the [section 7 application exception](APPLICATION-EXCEPTION.md) |
| [WIT contract](wit/toolsite.wit), [starter files](templates/handler/), Toolsite-authored app code in the [agent guide](templates/guide.md), and Toolsite-authored [example applications](examples/) | [MIT](LICENSE-MIT) |
| Toolsite-authored starter content emitted by `toolsite init`, `/scaffold` and `/examples`, including HTML, React, configuration, handler code, migrations and starter documentation | [MIT](LICENSE-MIT) |
| Your own application code and content | You choose, subject to the rights of anyone whose work you include. |

Keep the MIT copyright and permission notice with copies or substantial portions of the MIT material. Starter projects include it as `TOOLSITE-MIT.txt`. It applies to the supplied material and does not set a license for your work. Copying code from the AGPL-covered server into an application falls outside the exception.

## Hosting or distributing Toolsite

Commercial hosting and resale of Toolsite are permitted under the AGPL. If you modify Toolsite and let users interact with that version over a network, prominently offer those users the Corresponding Source of your version at no charge, as required by section 13. When distributing copies of Toolsite, follow the AGPL's notice, licensing and source requirements. A link to the upstream repository alone will not provide the source of your own changes.

## Contributions

The [contribution licensing terms](CONTRIBUTING.md#contribution-licensing) give Brennen Herbruck additional rights to contributions whose authors agree to them. The public licenses above continue to apply. The agreement does not retroactively cover earlier work or grant rights to third-party material.

## Third-party material

Third-party material retains its own terms. This includes application dependencies, the [rumqttd fork](examples/mqtt-broker/rumqttd/LICENSE) and its [notice](examples/mqtt-broker/rumqttd/NOTICE), [Inter](assets/fonts/Inter-OFL.txt) and the [initials font](assets/fonts/OFL.txt). Check the licenses of dependencies you add to an app.

The license texts and the section 7 exception govern if this summary differs from them.
